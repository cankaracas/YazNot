//! Central application state & local-first data/helper operations.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use serde_json::Value;
use wasm_bindgen_futures::spawn_local;
use web_sys::Range;

use yaznot_cloud::js_err::{CloudError, now_ms, parse_iso_ms};
use yaznot_cloud::native_bridge;
use yaznot_cloud::sync::SyncEngine;
use yaznot_cloud::vault::{self, WebLocalStorage};
use yaznot_core::i18n::{self, Lang};
use yaznot_core::models::{
    self, Group, Item, Section, SectionStructure, Settings, ShareRow, TrashEntry, TrashType,
    ViewType,
};

pub const LANG_KEY: &str = "yaznot_lang";
pub const GUIDE_SEEN_PREFIX: &str = "yaznot_guide_seen_1_0";
pub const AUTO_BACKUP_PREFIX: &str = "yaznot_last_auto_backup";
pub const TRASH_RETENTION_MS: u64 = 30 * 24 * 60 * 60 * 1000;
pub const AUTO_BACKUP_INTERVAL_MS: u64 = 24 * 60 * 60 * 1000;

pub type SharedState = Rc<RefCell<AppState>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveView {
    Empty,
    Section,
    Group,
    Editor,
}

#[derive(Debug, Clone)]
pub enum ModalPromptKind {
    RenameSection(String),
    RenameGroup {
        section_id: String,
        group_id: String,
    },
    RenameItem {
        section_id: String,
        group_id: Option<String>,
        item_id: String,
    },
    RenameEditorTitle,
    NewGroup(String),
    NewItem {
        section_id: String,
        group_id: Option<String>,
    },
    InsertLink,
}

#[derive(Debug, Clone)]
pub struct PendingImport {
    pub html: String,
    pub section_id: String,
    pub group_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PendingRestore {
    pub sections: Vec<Section>,
    pub settings: Option<Settings>,
}

#[derive(Debug, Clone)]
pub enum ShareTarget {
    Section(String),
    Group {
        section_id: String,
        group_id: String,
    },
    Item {
        section_id: String,
        group_id: Option<String>,
        item_id: String,
    },
}

#[derive(Default)]
pub struct TrashPersistQueue {
    pub in_flight: bool,
    pub pending: Option<(
        Option<yaznot_cloud::config::AppConfig>,
        Option<String>,
        String,
    )>,
}

pub struct AppState {
    pub config: Option<yaznot_cloud::config::AppConfig>,
    pub sync: SyncEngine,
    pub sync_in_flight: bool,
    pub sync_pending_rerun: bool,
    pub sections_persist_in_flight: bool,
    pub sections_persist_dirty: bool,
    pub sections_gen: u64,
    pub sections_force_replace: bool,
    pub trash_persist_queue: Rc<RefCell<TrashPersistQueue>>,
    pub is_desktop: bool,
    pub lang: Lang,
    pub active_uid: Option<String>,
    pub sections: Vec<Section>,
    pub settings: Settings,
    pub trash: Vec<TrashEntry>,
    pub active_view: ActiveView,
    pub active_section_id: Option<String>,
    pub active_group_id: Option<String>,
    pub active_item_id: Option<String>,
    pub editing_section_id: Option<String>,
    pub selection_mode: bool,
    pub selected_ids: HashSet<String>,
    pub last_selected_index: Option<usize>,
    pub editor_dirty: bool,
    pub editor_save_timer: Option<i32>,
    pub word_count_timer: Option<i32>,
    pub toolbar_state_timer: Option<i32>,
    pub saved_range: Option<Range>,
    pub prompt_kind: Option<ModalPromptKind>,
    pub pending_import: Option<PendingImport>,
    pub pending_restore: Option<PendingRestore>,
    pub restore_busy: bool,
    pub share_target: Option<ShareTarget>,
    pub shares_tab_incoming: bool,
    pub incoming_shares: Vec<ShareRow>,
    pub sent_shares: Vec<ShareRow>,
    pub pending_shares_count: usize,
    pub reader_open: bool,
    pub reader_bar_hidden: bool,
    pub palette_open: bool,
    pub palette_active_idx: usize,
    pub stt_busy: bool,
    pub stt_recording: bool,
    pub last_sections_sig: String,
    pub recent_pushed_sigs: Vec<String>,
    pub auth_add_mode: bool,
    pub auth_email: String,
    pub auth_cooldown: u32,
    pub auth_cooldown_timer: Option<i32>,
    pub pending_link_text: String,
}

#[derive(serde::Serialize)]
struct SectionsEnvelopeRef<'a> {
    sections: &'a [Section],
}

#[derive(serde::Serialize)]
struct TrashEnvelopeRef<'a> {
    items: &'a [TrashEntry],
}

impl AppState {
    pub fn new() -> Self {
        let store = WebLocalStorage;
        let lang = detect_lang(&store);
        Self {
            config: None,
            sync: SyncEngine::new(),
            sync_in_flight: false,
            sync_pending_rerun: false,
            sections_persist_in_flight: false,
            sections_persist_dirty: false,
            sections_gen: 0,
            sections_force_replace: false,
            trash_persist_queue: Rc::new(RefCell::new(TrashPersistQueue::default())),
            is_desktop: native_bridge::is_available(),
            lang,
            active_uid: None,
            sections: Vec::new(),
            settings: Settings::default(),
            trash: Vec::new(),
            active_view: ActiveView::Empty,
            active_section_id: None,
            active_group_id: None,
            active_item_id: None,
            editing_section_id: None,
            selection_mode: false,
            selected_ids: HashSet::new(),
            last_selected_index: None,
            editor_dirty: false,
            editor_save_timer: None,
            word_count_timer: None,
            toolbar_state_timer: None,
            saved_range: None,
            prompt_kind: None,
            pending_import: None,
            pending_restore: None,
            restore_busy: false,
            share_target: None,
            shares_tab_incoming: true,
            incoming_shares: Vec::new(),
            sent_shares: Vec::new(),
            pending_shares_count: 0,
            reader_open: false,
            reader_bar_hidden: false,
            palette_open: false,
            palette_active_idx: 0,
            stt_busy: false,
            stt_recording: false,
            last_sections_sig: String::new(),
            recent_pushed_sigs: Vec::new(),
            auth_add_mode: false,
            auth_email: String::new(),
            auth_cooldown: 0,
            auth_cooldown_timer: None,
            pending_link_text: String::new(),
        }
    }

    pub fn is_section_hidden(&self, id: &str) -> bool {
        self.settings
            .hidden_sections
            .get(id)
            .copied()
            .unwrap_or(false)
    }

    pub fn visible_sections(&self) -> Vec<&Section> {
        let mut list: Vec<&Section> = self
            .sections
            .iter()
            .filter(|s| !self.is_section_hidden(&s.id))
            .collect();
        list.sort_by_key(|s| s.sort_order);
        list
    }

    pub fn hidden_sections(&self) -> Vec<&Section> {
        let mut list: Vec<&Section> = self
            .sections
            .iter()
            .filter(|s| self.is_section_hidden(&s.id))
            .collect();
        list.sort_by_key(|s| s.sort_order);
        list
    }

    pub fn find_section(&self, id: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.id == id)
    }

    pub fn find_section_mut(&mut self, id: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.id == id)
    }

    pub fn find_group(&self, sec_id: &str, grp_id: &str) -> Option<&Group> {
        self.find_section(sec_id)?
            .groups
            .as_ref()?
            .iter()
            .find(|g| g.id == grp_id)
    }

    pub fn find_group_mut(&mut self, sec_id: &str, grp_id: &str) -> Option<&mut Group> {
        self.find_section_mut(sec_id)?
            .groups
            .as_mut()?
            .iter_mut()
            .find(|g| g.id == grp_id)
    }

    pub fn find_item(&self, sec_id: &str, grp_id: Option<&str>, item_id: &str) -> Option<&Item> {
        match grp_id {
            Some(gid) => self
                .find_group(sec_id, gid)?
                .items
                .iter()
                .find(|i| i.id == item_id),
            None => self
                .find_section(sec_id)?
                .items
                .as_ref()?
                .iter()
                .find(|i| i.id == item_id),
        }
    }

    pub fn find_item_mut(
        &mut self,
        sec_id: &str,
        grp_id: Option<&str>,
        item_id: &str,
    ) -> Option<&mut Item> {
        match grp_id {
            Some(gid) => self
                .find_group_mut(sec_id, gid)?
                .items
                .iter_mut()
                .find(|i| i.id == item_id),
            None => self
                .find_section_mut(sec_id)?
                .items
                .as_mut()?
                .iter_mut()
                .find(|i| i.id == item_id),
        }
    }

    pub fn record_pushed_sig(&mut self, sig: String) {
        if sig.is_empty() {
            return;
        }
        self.recent_pushed_sigs.retain(|s| s != &sig);
        self.recent_pushed_sigs.push(sig);
        if self.recent_pushed_sigs.len() > 16 {
            let drain = self.recent_pushed_sigs.len() - 16;
            self.recent_pushed_sigs.drain(..drain);
        }
    }

    pub fn uid(&self, prefix: &str) -> String {
        models::generate_uid(prefix, now_ms() as u64)
    }

    pub fn normalize_all(&mut self) {
        let lang = self.lang;
        for (i, s) in self.sections.iter_mut().enumerate() {
            s.ensure_normalized_with_lang(i, lang);
            if s.hidden && !self.settings.hidden_sections.contains_key(&s.id) {
                self.settings.hidden_sections.insert(s.id.clone(), true);
            }
        }
        self.sections.sort_by_key(|s| s.sort_order);
        self.last_sections_sig = models::sections_signature(&self.sections);
    }

    pub fn prune_old_trash(&mut self) -> bool {
        let cutoff = (now_ms() as u64).saturating_sub(TRASH_RETENTION_MS);
        let before = self.trash.len();
        self.trash.retain(|e| e.deleted_at >= cutoff);
        self.trash.len() != before
    }

    pub fn persist_settings(&self) {
        let uid = self.active_uid.clone();
        let val = serde_json::to_value(&self.settings).unwrap_or(Value::Null);
        spawn_local(async move {
            let _ = yaznot_cloud::idb::raw_set(
                &yaznot_cloud::idb::ns_key(uid.as_deref(), "settings"),
                &val,
            )
            .await;
        });
    }

    pub fn persist_trash(&mut self) {
        let cfg = self.config.clone();
        let uid = self.active_uid.clone();
        let json_str = serde_json::to_string(&TrashEnvelopeRef { items: &self.trash })
            .unwrap_or_else(|_| r#"{"items":[]}"#.to_string());
        let queue = self.trash_persist_queue.clone();
        {
            let mut q = queue.borrow_mut();
            q.pending = Some((cfg, uid, json_str));
            if q.in_flight {
                return;
            }
            q.in_flight = true;
        }
        spawn_local(async move {
            struct TrashGuard(Rc<RefCell<TrashPersistQueue>>);
            impl Drop for TrashGuard {
                fn drop(&mut self) {
                    if let Ok(mut q) = self.0.try_borrow_mut() {
                        q.in_flight = false;
                    }
                }
            }
            let _guard = TrashGuard(queue.clone());
            let store = WebLocalStorage;
            loop {
                let next = queue.borrow_mut().pending.take();
                let Some((cfg, uid, json_str)) = next else {
                    break;
                };
                let _ = yaznot_cloud::idb::raw_set_json_str(
                    &yaznot_cloud::idb::ns_key(uid.as_deref(), "trash"),
                    &json_str,
                )
                .await;
                let mut meta = yaznot_cloud::sync::get_meta(&store, uid.as_deref(), "trash");
                meta.local_updated_at = now_ms() as u64;
                yaznot_cloud::sync::set_meta(&store, uid.as_deref(), "trash", &meta);

                if let (Some(cfg), Some(uid)) = (cfg, uid) {
                    yaznot_cloud::sync::mark_dirty(&store, Some(&uid), "trash");
                    let (write_ms, write_iso) = yaznot_cloud::sync::next_monotonic_write_iso(
                        now_ms(),
                        meta.cloud_updated_at,
                    );
                    if let Ok(server_iso) = yaznot_cloud::rest::kv_upsert_raw(
                        &cfg, &store, &uid, "trash", &json_str, &write_iso,
                    )
                    .await
                    {
                        let final_iso = server_iso.unwrap_or(write_iso);
                        let mut m = yaznot_cloud::sync::get_meta(&store, Some(&uid), "trash");
                        m.cloud_sig = yaznot_core::text::quick_hash(&json_str);
                        m.cloud_updated_at = parse_iso_ms(&final_iso).max(write_ms);
                        m.cloud_updated_at_raw = final_iso;
                        yaznot_cloud::sync::set_meta(&store, Some(&uid), "trash", &m);
                        if queue.borrow().pending.is_none() {
                            yaznot_cloud::sync::mark_clean(&store, Some(&uid), "trash");
                        }
                    }
                }
            }
        });
    }
}

pub fn persist_sections_async(state: &SharedState) {
    {
        let mut st = state.borrow_mut();
        st.sections_gen = st.sections_gen.wrapping_add(1);
        let sig = models::sections_signature(&st.sections);
        st.last_sections_sig = sig.clone();
        st.record_pushed_sig(sig);
        st.sections_persist_dirty = true;
        if st.sections_persist_in_flight {
            return;
        }
        st.sections_persist_in_flight = true;
    }
    let st_clone = state.clone();
    spawn_local(async move {
        struct SectionsPersistGuard(SharedState);
        impl Drop for SectionsPersistGuard {
            fn drop(&mut self) {
                let (rerun_persist, trigger_sync) = if let Ok(mut st) = self.0.try_borrow_mut() {
                    st.sections_persist_in_flight = false;
                    let rerun_persist = st.sections_persist_dirty;
                    let trigger_sync =
                        !rerun_persist && st.sync_pending_rerun && !st.sync_in_flight;
                    (rerun_persist, trigger_sync)
                } else {
                    (false, false)
                };
                if rerun_persist {
                    let s = self.0.clone();
                    spawn_local(async move {
                        persist_sections_async(&s);
                    });
                } else if trigger_sync {
                    let s = self.0.clone();
                    spawn_local(async move {
                        crate::sync_from_cloud_once(&s).await;
                    });
                }
            }
        }
        let _guard = SectionsPersistGuard(st_clone.clone());
        let store = WebLocalStorage;
        loop {
            let (cfg, uid, mut snap_gen, mut snap_sig, force_replace, mut json_str) = {
                let mut st = st_clone.borrow_mut();
                if !st.sections_persist_dirty {
                    break;
                }
                st.sections_persist_dirty = false;
                let force_replace = std::mem::take(&mut st.sections_force_replace);
                let snap_gen = st.sections_gen;
                let snap_sig = models::sections_signature(&st.sections);
                let serialized = serde_json::to_string(&SectionsEnvelopeRef {
                    sections: &st.sections,
                })
                .unwrap_or_else(|_| r#"{"sections":[]}"#.to_string());
                (
                    st.config.clone(),
                    st.active_uid.clone(),
                    snap_gen,
                    snap_sig,
                    force_replace,
                    serialized,
                )
            };

            let ns = yaznot_cloud::idb::ns_key(uid.as_deref(), "sections");
            let _ = yaznot_cloud::idb::raw_set_json_str(&ns, &json_str).await;
            let mut meta = yaznot_cloud::sync::get_meta(&store, uid.as_deref(), "sections");
            meta.local_updated_at = now_ms();
            yaznot_cloud::sync::set_meta(&store, uid.as_deref(), "sections", &meta);

            if let (Some(cfg), Some(uid)) = (cfg, uid) {
                yaznot_cloud::sync::mark_dirty(&store, Some(&uid), "sections");

                // Coordinate with sync_from_cloud_once: if a pull/flush is already in flight,
                // let that pass flush our newly written local dirty key instead of racing kv_upsert!
                let defer_to_sync = {
                    let mut st = st_clone.borrow_mut();
                    if st.sync_in_flight {
                        st.sync_pending_rerun = true;
                        true
                    } else {
                        false
                    }
                };
                if defer_to_sync {
                    crate::ui::shell::update_sync_indicator(&st_clone);
                    continue;
                }

                // Pre-push cloud check & three-way baseline merge when baseline is missing or stale (> 10s).
                // Skipped for explicit destructive backup restore (`replace = true`).
                let now_u64 = now_ms();
                if !force_replace
                    && (meta.cloud_updated_at == 0
                        || meta.cloud_sig.is_empty()
                        || now_u64.saturating_sub(meta.cloud_updated_at) > 10_000)
                    && let Ok(Some(cloud_row)) =
                        yaznot_cloud::rest::kv_get(&cfg, &store, &uid, "sections").await
                {
                    let cloud_time = parse_iso_ms(&cloud_row.updated_at);
                    let cloud_sig =
                        yaznot_cloud::sync::content_signature("sections", &cloud_row.value);
                    meta = yaznot_cloud::sync::get_meta(&store, Some(&uid), "sections");
                    let cloud_changed = yaznot_cloud::sync::is_cloud_changed_from_baseline(
                        &meta,
                        &cloud_sig,
                        &cloud_row.updated_at,
                        cloud_time,
                    );
                    if !cloud_changed {
                        meta.cloud_sig = cloud_sig;
                        meta.cloud_updated_at = meta.cloud_updated_at.max(cloud_time);
                        meta.cloud_updated_at_raw = cloud_row.updated_at;
                        yaznot_cloud::sync::set_meta(&store, Some(&uid), "sections", &meta);
                    } else if let Ok(cloud_env) =
                        serde_json::from_value::<models::SectionsEnvelope>(cloud_row.value)
                    {
                        let local_trash = st_clone.borrow().trash.clone();
                        let cloud_trash = yaznot_cloud::rest::kv_get(&cfg, &store, &uid, "trash")
                            .await
                            .ok()
                            .flatten()
                            .and_then(|r| {
                                serde_json::from_value::<models::TrashEnvelope>(r.value).ok()
                            })
                            .map(|t| t.items)
                            .unwrap_or_default();
                        let trash_snapshot = if cloud_trash.is_empty() {
                            local_trash
                        } else {
                            let merged_trash = models::merge_trash_lww(
                                &local_trash,
                                &cloud_trash,
                                now_ms(),
                                TRASH_RETENTION_MS,
                            );
                            if let Ok(tv) = serde_json::to_string(&TrashEnvelopeRef {
                                items: &merged_trash,
                            }) {
                                let _ = yaznot_cloud::idb::raw_set_json_str(
                                    &yaznot_cloud::idb::ns_key(Some(&uid), "trash"),
                                    &tv,
                                )
                                .await;
                            }
                            let mut st = st_clone.borrow_mut();
                            st.trash = merged_trash.clone();
                            st.prune_old_trash();
                            merged_trash
                        };

                        // Re-read CURRENT live `st.sections`, merge, and apply synchronously so
                        // edits typed during network/IDB awaits are never clobbered.
                        let merge_outcome = {
                            let mut st = st_clone.borrow_mut();
                            let live_sig = models::sections_signature(&st.sections);
                            let cur_sec = st
                                .editing_section_id
                                .clone()
                                .or_else(|| st.active_section_id.clone());
                            let cur_grp = st.active_group_id.clone();
                            let cur_item = st.active_item_id.clone();
                            let before_active = cur_sec
                                .as_deref()
                                .zip(cur_item.as_deref())
                                .and_then(|(s, i)| st.find_item(s, cur_grp.as_deref(), i).cloned());
                            let renaming_title =
                                matches!(st.prompt_kind, Some(ModalPromptKind::RenameEditorTitle));
                            let is_editor = st.active_view == ActiveView::Editor;
                            let editor_busy =
                                st.editor_dirty || st.editor_save_timer.is_some() || renaming_title;

                            let merged = models::merge_sections_lww(
                                &st.sections,
                                &cloud_env.sections,
                                &trash_snapshot,
                            );
                            let merged_sig = models::sections_signature(&merged);
                            if merged_sig != live_sig {
                                st.sections = merged;
                                st.normalize_all();
                                let new_sig = models::sections_signature(&st.sections);
                                let after_active =
                                    cur_sec.as_deref().zip(cur_item.as_deref()).and_then(
                                        |(s, i)| st.find_item(s, cur_grp.as_deref(), i).cloned(),
                                    );
                                let active_changed_remotely = is_editor
                                    && match (before_active.as_ref(), after_active.as_ref()) {
                                        (Some(b), Some(a)) => {
                                            crate::ui::editor::can_refresh_open_editor(
                                                st.editor_dirty || renaming_title,
                                                st.editor_save_timer.is_some(),
                                                b.updated_at,
                                                a.updated_at,
                                            ) && (a.title != b.title || a.content != b.content)
                                        }
                                        _ => false,
                                    };
                                st.sections_gen = st.sections_gen.wrapping_add(1);
                                snap_gen = st.sections_gen;
                                snap_sig = new_sig.clone();
                                st.last_sections_sig = new_sig.clone();
                                st.record_pushed_sig(new_sig);
                                let serialized = serde_json::to_string(&SectionsEnvelopeRef {
                                    sections: &st.sections,
                                })
                                .ok();
                                Some((
                                    true,
                                    serialized,
                                    is_editor,
                                    editor_busy,
                                    active_changed_remotely,
                                ))
                            } else if st.sections_gen != snap_gen {
                                snap_gen = st.sections_gen;
                                snap_sig = live_sig;
                                let serialized = serde_json::to_string(&SectionsEnvelopeRef {
                                    sections: &st.sections,
                                })
                                .ok();
                                Some((false, serialized, is_editor, editor_busy, false))
                            } else {
                                None
                            }
                        };

                        if let Some((
                            merged_changed,
                            serialized,
                            is_editor,
                            _editor_busy,
                            refresh_ed,
                        )) = merge_outcome
                        {
                            if let Some(s) = serialized {
                                json_str = s;
                                let _ = yaznot_cloud::idb::raw_set_json_str(&ns, &json_str).await;
                            }
                            if merged_changed {
                                crate::ui::shell::render_sidebar(&st_clone);
                                if is_editor {
                                    if refresh_ed {
                                        crate::ui::editor::refresh_open_editor_from_state(
                                            &st_clone,
                                        );
                                    }
                                } else {
                                    crate::ui::views::render_current_view(&st_clone);
                                }
                                yaznot_cloud::sync::log_conflict(
                                    &store,
                                    Some(&uid),
                                    "sections",
                                    "merged",
                                    "kayit oncesi bulut ve yerel degisiklikler birlestirildi",
                                    now_ms(),
                                );
                            }
                        }

                        meta.cloud_sig = cloud_sig;
                        meta.cloud_updated_at = meta.cloud_updated_at.max(cloud_time);
                        meta.cloud_updated_at_raw = cloud_row.updated_at;
                        yaznot_cloud::sync::set_meta(&store, Some(&uid), "sections", &meta);
                    }
                }

                // If another edit arrived while pre-push checks were awaiting, loop immediately
                // so we upload the newest state rather than an older snapshot.
                if st_clone.borrow().sections_persist_dirty {
                    continue;
                }

                {
                    let mut st = st_clone.borrow_mut();
                    st.record_pushed_sig(snap_sig.clone());
                }
                let (write_ms, write_iso) =
                    yaznot_cloud::sync::next_monotonic_write_iso(now_ms(), meta.cloud_updated_at);
                match yaznot_cloud::rest::kv_upsert_raw(
                    &cfg, &store, &uid, "sections", &json_str, &write_iso,
                )
                .await
                {
                    Ok(server_iso) => {
                        let final_iso = server_iso.unwrap_or(write_iso);
                        let mut m = yaznot_cloud::sync::get_meta(&store, Some(&uid), "sections");
                        m.cloud_sig = snap_sig;
                        m.cloud_updated_at = parse_iso_ms(&final_iso).max(write_ms);
                        m.cloud_updated_at_raw = final_iso;
                        yaznot_cloud::sync::set_meta(&store, Some(&uid), "sections", &m);

                        let (no_newer_edit, can_mark_saved, msg) = {
                            let st = st_clone.borrow();
                            let no_newer =
                                !st.sections_persist_dirty && st.sections_gen == snap_gen;
                            (
                                no_newer,
                                no_newer && !st.editor_dirty && st.editor_save_timer.is_none(),
                                st.lang.pick("Kaydedildi", "Saved"),
                            )
                        };
                        if no_newer_edit {
                            yaznot_cloud::sync::mark_clean(&store, Some(&uid), "sections");
                        }
                        if can_mark_saved
                            && let Some(doc) = web_sys::window().and_then(|w| w.document())
                            && let Some(el) = doc.get_element_by_id("editor-save-status")
                        {
                            el.set_text_content(Some(msg));
                            el.set_class_name("save-status");
                        }
                    }
                    Err(err) => {
                        web_sys::console::warn_1(&wasm_bindgen::JsValue::from_str(&format!(
                            "[yaznot] cloud save failed: {err}"
                        )));
                        if let Some(doc) = web_sys::window().and_then(|w| w.document())
                            && let Some(el) = doc.get_element_by_id("editor-save-status")
                        {
                            let (can_update, msg) = {
                                let st = st_clone.borrow();
                                (
                                    !st.editor_dirty && st.editor_save_timer.is_none(),
                                    st.lang.pick(
                                        "Yerel kayıt (bulut bekliyor)",
                                        "Saved locally (cloud pending)",
                                    ),
                                )
                            };
                            if can_update {
                                el.set_text_content(Some(msg));
                                el.set_class_name("save-status");
                            }
                        }
                        if let Some(win) = web_sys::window()
                            && win.navigator().on_line()
                        {
                            let retry_st = st_clone.clone();
                            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                                let should_retry = {
                                    let st = retry_st.borrow();
                                    st.active_uid.is_some()
                                        && st.config.is_some()
                                        && !st.sections_persist_in_flight
                                };
                                if should_retry {
                                    persist_sections_async(&retry_st);
                                }
                            });
                            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                                wasm_bindgen::JsCast::unchecked_ref(cb.as_ref()),
                                5_000,
                            );
                        }
                    }
                }
            } else if let Some(doc) = web_sys::window().and_then(|w| w.document())
                && let Some(el) = doc.get_element_by_id("editor-save-status")
            {
                let (can_mark_saved, msg) = {
                    let st = st_clone.borrow();
                    (
                        !st.editor_dirty && st.editor_save_timer.is_none(),
                        st.lang.pick("Kaydedildi", "Saved"),
                    )
                };
                if can_mark_saved {
                    el.set_text_content(Some(msg));
                    el.set_class_name("save-status");
                }
            }
            crate::ui::shell::update_sync_indicator(&st_clone);
        }
    });
}

/// Awaitable local-only IndexedDB persistence (`tx.oncomplete`), used before `location.reload()`
/// on account switch / sign-out so unsaved edits are durably committed.
pub async fn persist_sections_local_now(state: &SharedState) {
    let (uid, json_str) = {
        let mut st = state.borrow_mut();
        st.sections_gen = st.sections_gen.wrapping_add(1);
        let serialized = serde_json::to_string(&SectionsEnvelopeRef {
            sections: &st.sections,
        })
        .unwrap_or_else(|_| r#"{"sections":[]}"#.to_string());
        (st.active_uid.clone(), serialized)
    };
    let store = WebLocalStorage;
    let _ = yaznot_cloud::idb::raw_set_json_str(
        &yaznot_cloud::idb::ns_key(uid.as_deref(), "sections"),
        &json_str,
    )
    .await;
    if uid.is_some() {
        let mut meta = yaznot_cloud::sync::get_meta(&store, uid.as_deref(), "sections");
        meta.local_updated_at = now_ms();
        yaznot_cloud::sync::set_meta(&store, uid.as_deref(), "sections", &meta);
        yaznot_cloud::sync::mark_dirty(&store, uid.as_deref(), "sections");
    }
}

#[allow(dead_code)]
pub fn persist_sections_local_only(state: &SharedState) {
    let st = state.clone();
    spawn_local(async move {
        persist_sections_local_now(&st).await;
    });
}

pub fn detect_lang(store: &dyn vault::KeyValueStorage) -> Lang {
    if let Some(v) = store.get(LANG_KEY) {
        return Lang::from_code(&v);
    }
    let nav_lang = web_sys::window()
        .and_then(|w| w.navigator().language())
        .unwrap_or_else(|| "tr".to_string());
    if nav_lang.to_ascii_lowercase().starts_with("tr") {
        Lang::Tr
    } else {
        Lang::En
    }
}

pub fn uid_scoped_key(prefix: &str, uid: Option<&str>) -> String {
    match uid {
        Some(u) if !u.is_empty() => format!("{prefix}:{u}"),
        _ => prefix.to_string(),
    }
}

pub fn restore_trash_entry(st: &mut AppState, entry: &TrashEntry) -> bool {
    let now = now_ms() as u64;
    match entry.entry_type {
        TrashType::Section => {
            let Ok(mut sec) = serde_json::from_value::<Section>(entry.payload.clone()) else {
                return false;
            };
            if st.sections.iter().any(|s| s.id == sec.id) {
                return false;
            }
            let max_order = st.sections.iter().map(|s| s.sort_order).max().unwrap_or(0);
            sec.sort_order = if st.sections.is_empty() {
                0
            } else {
                max_order + 1
            };
            sec.hidden = false;
            sec.updated_at = models::bump_timestamp(
                sec.updated_at.max(sec.created_at).max(entry.deleted_at),
                now,
            );
            st.settings.hidden_sections.remove(&sec.id);
            sec.ensure_normalized(sec.sort_order);
            st.sections.push(sec);
            true
        }
        TrashType::Group => {
            let Ok(mut grp) = serde_json::from_value::<Group>(entry.payload.clone()) else {
                return false;
            };
            grp.updated_at = models::bump_timestamp(
                grp.updated_at.max(grp.created_at).max(entry.deleted_at),
                now,
            );
            if let Some(sec_id) = entry.section_id.as_deref() {
                let gen_name = st.lang.pick("Genel", "General").to_string();
                if let Some(sec) = st.find_section_mut(sec_id) {
                    if sec.structure != SectionStructure::Grouped {
                        let old_items = sec.items.take().unwrap_or_default();
                        sec.structure = SectionStructure::Grouped;
                        let mut groups = Vec::new();
                        if !old_items.is_empty() {
                            groups.push(Group {
                                id: models::generate_uid("g", now),
                                name: gen_name,
                                icon: "📁".to_string(),
                                sort_order: 0,
                                items: old_items,
                                created_at: now,
                                updated_at: now,
                                extra: Default::default(),
                            });
                        }
                        sec.groups = Some(groups);
                    }
                    let groups = sec.groups.get_or_insert_with(Vec::new);
                    let idx = (entry.index.max(0) as usize).min(groups.len());
                    groups.insert(idx, grp);
                    return true;
                }
            }
            let rec_id = ensure_recovery_section(st, now);
            if let Some(rec) = st.find_section_mut(&rec_id) {
                for mut it in grp.items {
                    it.id = models::generate_uid("i", now);
                    rec.items.get_or_insert_with(Vec::new).push(it);
                }
            }
            true
        }
        TrashType::Item => {
            let Ok(mut item) = serde_json::from_value::<Item>(entry.payload.clone()) else {
                return false;
            };
            item.updated_at = models::bump_timestamp(
                item.updated_at.max(item.created_at).max(entry.deleted_at),
                now,
            );
            if let Some(sec_id) = entry.section_id.as_deref() {
                if let Some(grp_id) = entry.group_id.as_deref() {
                    if let Some(grp) = st.find_group_mut(sec_id, grp_id) {
                        let idx = (entry.index.max(0) as usize).min(grp.items.len());
                        grp.items.insert(idx, item);
                        return true;
                    }
                } else if let Some(sec) = st.find_section_mut(sec_id)
                    && sec.structure == SectionStructure::Flat
                {
                    let items = sec.items.get_or_insert_with(Vec::new);
                    let idx = (entry.index.max(0) as usize).min(items.len());
                    items.insert(idx, item);
                    return true;
                }
            }
            let rec_id = ensure_recovery_section(st, now);
            if let Some(rec) = st.find_section_mut(&rec_id) {
                rec.items.get_or_insert_with(Vec::new).push(item);
            }
            true
        }
    }
}

fn ensure_recovery_section(st: &mut AppState, now: u64) -> String {
    if let Some(existing) = st.sections.iter().find(|s| s.recovery == Some(true)) {
        return existing.id.clone();
    }
    let id = models::generate_uid("s", now);
    let max_order = st.sections.iter().map(|s| s.sort_order).max().unwrap_or(0);
    st.sections.push(Section {
        id: id.clone(),
        name: st.lang.pick("Geri Yüklenenler", "Recovered").to_string(),
        structure: SectionStructure::Flat,
        view_type: ViewType::List,
        icon: "♻️".to_string(),
        color: "#e8c34a".to_string(),
        sort_order: if st.sections.is_empty() {
            0
        } else {
            max_order + 1
        },
        hidden: false,
        recovery: Some(true),
        items: Some(Vec::new()),
        groups: None,
        created_at: now,
        updated_at: now,
        extra: Default::default(),
    });
    id
}

pub fn describe_cloud_auth_error(lang: Lang, err: &CloudError) -> (String, Option<u32>) {
    i18n::describe_auth_error(lang, &err.to_string())
}
