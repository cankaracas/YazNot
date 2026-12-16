//! All secondary modals: Prompt, Section, Settings, Stats, Hidden, Trash, Move, Shares, Import, Restore, and Guide.

use std::collections::HashSet;

use serde_json::{Value, json};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, FileReader, HtmlInputElement, HtmlSelectElement, KeyboardEvent};

use yaznot_cloud::js_err::now_ms;
use yaznot_cloud::native_bridge;
use yaznot_cloud::rest;
use yaznot_cloud::vault::{self, WebLocalStorage};
use yaznot_core::guide;
use yaznot_core::html::{html_to_markdown, sanitize_html, text_to_html};
use yaznot_core::i18n::{self, Lang};
use yaznot_core::markdown::{LineJoinMode, markdown_to_html};
use yaznot_core::models::{
    self, BackupPayload, EditorWidth, Group, Item, Section, SectionStructure, Settings, ShareRow,
    Theme, ViewType,
};
#[cfg(feature = "pdf-wasm")]
use yaznot_core::pdf_extract::extract_text_from_bytes;
use yaznot_core::stats;
use yaznot_core::text::escape_html_simple;

use crate::dom;
use crate::state::{
    ActiveView, GUIDE_SEEN_PREFIX, LANG_KEY, ModalPromptKind, PendingImport, PendingRestore,
    ShareTarget, SharedState, persist_sections_async, uid_scoped_key,
};
use crate::theme;
use crate::ui::shell::{render_sidebar, show_confirm, show_toast, update_sync_indicator};

pub fn clear_modal_state(state: &SharedState, modal_id: &str) {
    match modal_id {
        "modal" => {
            let mut st = state.borrow_mut();
            st.prompt_kind = None;
            st.pending_link_text.clear();
        }
        "section-modal" => {
            EDITING_SECTION_ID.with(|e| *e.borrow_mut() = None);
        }
        "move-modal" => {
            let mut st = state.borrow_mut();
            if !st.selection_mode {
                st.selected_ids.clear();
                st.last_selected_index = None;
            }
        }
        "share-send-modal" => {
            state.borrow_mut().share_target = None;
        }
        "import-modal" => {
            state.borrow_mut().pending_import = None;
            dom::set_html("import-preview", "");
        }
        "restore-modal" => {
            state.borrow_mut().pending_restore = None;
        }
        "stats-modal" => {
            dom::set_html("stats-grid", "");
        }
        "trash-modal" => {
            dom::set_html("trash-list", "");
        }
        "guide-modal" => {
            dom::set_html("guide-body", "");
            dom::toggle_body_class("guide-open", false);
        }
        _ => {}
    }
}

pub fn close_all_modals(state: &SharedState) {
    if state.borrow().restore_busy {
        return;
    }
    {
        let mut st = state.borrow_mut();
        st.prompt_kind = None;
        st.pending_link_text.clear();
        st.share_target = None;
        st.pending_import = None;
        st.pending_restore = None;
        if !st.selection_mode {
            st.selected_ids.clear();
            st.last_selected_index = None;
        }
    }
    EDITING_SECTION_ID.with(|e| *e.borrow_mut() = None);
    for id in [
        "modal",
        "section-modal",
        "settings-modal",
        "stats-modal",
        "hidden-modal",
        "trash-modal",
        "move-modal",
        "share-send-modal",
        "shares-modal",
        "import-modal",
        "restore-modal",
        "guide-modal",
    ] {
        dom::set_hidden(id, true);
    }
    for heavy_id in ["guide-body", "trash-list", "stats-grid", "import-preview"] {
        dom::set_html(heavy_id, "");
    }
    dom::toggle_body_class("guide-open", false);
}

#[cfg(feature = "pdf-wasm")]
fn extract_pdf_fallback(bytes: &[u8]) -> Result<String, String> {
    extract_text_from_bytes(bytes)
}

#[cfg(not(feature = "pdf-wasm"))]
fn extract_pdf_fallback(_bytes: &[u8]) -> Result<String, String> {
    Err("PDF extraction requires desktop bridge".to_string())
}

pub fn any_modal_open() -> bool {
    for id in [
        "modal",
        "section-modal",
        "settings-modal",
        "stats-modal",
        "hidden-modal",
        "trash-modal",
        "move-modal",
        "share-send-modal",
        "shares-modal",
        "import-modal",
        "restore-modal",
        "guide-modal",
        "stt-modal",
    ] {
        if let Some(el) = dom::by_id(id)
            && !el.class_list().contains("hidden")
        {
            return true;
        }
    }
    false
}

// ===== 1. Generic Prompt Modal =====

pub fn open_prompt(state: &SharedState, kind: ModalPromptKind) {
    let (title, initial, placeholder) = {
        let st = state.borrow();
        let l = st.lang;
        match &kind {
            ModalPromptKind::RenameSection(sid) => (
                l.pick("Bölümü Yeniden Adlandır", "Rename section"),
                st.find_section(sid)
                    .map(|s| s.name.clone())
                    .unwrap_or_default(),
                l.pick("Bölüm adı", "Section name"),
            ),
            ModalPromptKind::RenameGroup {
                section_id,
                group_id,
            } => (
                l.pick("Grubu Yeniden Adlandır", "Rename group"),
                st.find_group(section_id, group_id)
                    .map(|g| g.name.clone())
                    .unwrap_or_default(),
                l.pick("Grup adı", "Group name"),
            ),
            ModalPromptKind::RenameItem {
                section_id,
                group_id,
                item_id,
            } => {
                let cur = st
                    .find_item(section_id, group_id.as_deref(), item_id)
                    .map(|it| it.title.clone())
                    .unwrap_or_default();
                (
                    l.pick("Notu Yeniden Adlandır", "Rename note"),
                    cur,
                    l.pick("Not başlığı", "Note title"),
                )
            }
            ModalPromptKind::RenameEditorTitle => {
                let cur = st
                    .editing_section_id
                    .as_deref()
                    .or(st.active_section_id.as_deref())
                    .zip(st.active_item_id.as_deref())
                    .and_then(|(s, i)| st.find_item(s, st.active_group_id.as_deref(), i))
                    .map(|it| it.title.clone())
                    .unwrap_or_default();
                (
                    l.pick("Başlığı Yeniden Adlandır", "Rename title"),
                    cur,
                    l.pick("Notun başlığı", "Note title"),
                )
            }
            ModalPromptKind::NewGroup(_) => (
                l.pick("Yeni Grup", "New group"),
                String::new(),
                l.pick("Grup adı", "Group name"),
            ),
            ModalPromptKind::NewItem { .. } => (
                l.pick("Yeni Öğe", "New item"),
                String::new(),
                l.pick("Başlık", "Title"),
            ),
            ModalPromptKind::InsertLink => (
                l.pick("Bağlantı Ekle", "Add link"),
                "https://".to_string(),
                l.pick("Bağlantı adresi", "Link address"),
            ),
        }
    };
    state.borrow_mut().prompt_kind = Some(kind);
    dom::set_text("modal-title", title);
    if let Some(inp) = dom::input_by_id("modal-input") {
        inp.set_value(&initial);
        let _ = inp.set_attribute("placeholder", placeholder);
    }
    dom::set_hidden("modal", false);
    dom::push_back_sentinel();
    if let Some(inp) = dom::input_by_id("modal-input") {
        let _ = inp.focus();
        inp.select();
    }
}

fn submit_prompt(state: &SharedState) {
    let val = dom::input_by_id("modal-input")
        .map(|i| i.value().trim().to_string())
        .unwrap_or_default();
    let kind = state.borrow_mut().prompt_kind.take();
    dom::set_hidden("modal", true);
    let Some(kind) = kind else {
        clear_modal_state(state, "modal");
        return;
    };
    if val.is_empty() {
        clear_modal_state(state, "modal");
        return;
    }

    let now = now_ms() as u64;
    match kind {
        ModalPromptKind::RenameSection(sid) => {
            if let Some(s) = state.borrow_mut().find_section_mut(&sid) {
                s.name = val;
                s.updated_at = models::bump_timestamp(s.updated_at.max(s.created_at), now);
            }
            persist_sections_async(state);
            render_sidebar(state);
            crate::ui::views::render_current_view(state);
        }
        ModalPromptKind::RenameGroup {
            section_id,
            group_id,
        } => {
            if let Some(g) = state.borrow_mut().find_group_mut(&section_id, &group_id) {
                g.name = val;
                g.updated_at = models::bump_timestamp(g.updated_at.max(g.created_at), now);
            }
            persist_sections_async(state);
            crate::ui::views::render_current_view(state);
        }
        ModalPromptKind::RenameItem {
            section_id,
            group_id,
            item_id,
        } => {
            if let Some(it) =
                state
                    .borrow_mut()
                    .find_item_mut(&section_id, group_id.as_deref(), &item_id)
            {
                it.title = val;
                it.updated_at = models::bump_timestamp(it.updated_at.max(it.created_at), now);
            }
            persist_sections_async(state);
            render_sidebar(state);
            crate::ui::views::render_current_view(state);
        }
        ModalPromptKind::RenameEditorTitle => {
            crate::ui::editor::flush_editor_snapshot_only(state);
            let lang = {
                let mut st = state.borrow_mut();
                let sid = st
                    .editing_section_id
                    .clone()
                    .or_else(|| st.active_section_id.clone());
                let gid = st.active_group_id.clone();
                let iid = st.active_item_id.clone();
                if let (Some(s), Some(i)) = (sid, iid)
                    && let Some(it) = st.find_item_mut(&s, gid.as_deref(), &i)
                {
                    it.title = val.clone();
                    it.updated_at = models::bump_timestamp(it.updated_at.max(it.created_at), now);
                }
                st.lang
            };
            dom::set_text("editor-title", &val);
            dom::set_text(
                "editor-save-status",
                lang.pick("Kaydediliyor...", "Saving..."),
            );
            if let Some(el) = dom::by_id("editor-save-status") {
                el.set_class_name("save-status saving");
            }
            persist_sections_async(state);
        }
        ModalPromptKind::NewGroup(sid) => {
            let gid = state.borrow().uid("g");
            if let Some(sec) = state.borrow_mut().find_section_mut(&sid) {
                let gs = sec.groups.get_or_insert_with(Vec::new);
                let order = gs.len();
                gs.push(Group {
                    id: gid,
                    name: val,
                    icon: "📁".to_string(),
                    sort_order: order,
                    items: Vec::new(),
                    created_at: now,
                    updated_at: now,
                    extra: Default::default(),
                });
                sec.updated_at = models::bump_timestamp(sec.updated_at.max(sec.created_at), now);
            }
            persist_sections_async(state);
            crate::ui::views::render_current_view(state);
        }
        ModalPromptKind::NewItem {
            section_id,
            group_id,
        } => {
            let iid = state.borrow().uid("i");
            {
                let mut st = state.borrow_mut();
                let it = Item {
                    id: iid.clone(),
                    title: val,
                    content: String::new(),
                    images: Vec::new(),
                    created_at: now,
                    updated_at: now,
                    extra: Default::default(),
                };
                if let Some(ref gid) = group_id {
                    if let Some(g) = st.find_group_mut(&section_id, gid) {
                        g.items.push(it);
                        g.updated_at = models::bump_timestamp(g.updated_at.max(g.created_at), now);
                    }
                } else if let Some(s) = st.find_section_mut(&section_id) {
                    s.items.get_or_insert_with(Vec::new).push(it);
                    s.updated_at = models::bump_timestamp(s.updated_at.max(s.created_at), now);
                }
            }
            persist_sections_async(state);
            crate::ui::editor::open_item_editor(state, &section_id, group_id.as_deref(), &iid);
        }
        ModalPromptKind::InsertLink => {
            let url = if val.starts_with("http://")
                || val.starts_with("https://")
                || val.starts_with("mailto:")
                || val.starts_with('#')
            {
                val
            } else {
                format!("https://{val}")
            };
            let saved_label = std::mem::take(&mut state.borrow_mut().pending_link_text);
            let label = if !saved_label.is_empty() {
                saved_label
            } else {
                url.clone()
            };
            let html = format!(
                r#"<a href="{}" target="_blank" rel="noopener noreferrer">{}</a>"#,
                escape_html_simple(&url),
                escape_html_simple(&label)
            );
            crate::ui::editor::insert_html_at_caret(state, &html);
        }
    }
}

// ===== 2. Section Create/Edit Modal =====

thread_local! {
    static EDITING_SECTION_ID: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

pub fn open_section_modal(state: &SharedState, edit_id: Option<String>) {
    EDITING_SECTION_ID.with(|e| *e.borrow_mut() = edit_id.clone());
    let (lang, sec_opt) = {
        let st = state.borrow();
        let sec = edit_id
            .as_deref()
            .and_then(|id| st.find_section(id).cloned());
        (st.lang, sec)
    };
    dom::set_text(
        "section-modal-title",
        if sec_opt.is_some() {
            lang.pick("Bölümü Düzenle", "Edit section")
        } else {
            lang.pick("Yeni Bölüm", "New section")
        },
    );
    let name = sec_opt.as_ref().map(|s| s.name.as_str()).unwrap_or("");
    let struct_str = sec_opt
        .as_ref()
        .map(|s| {
            if s.structure == SectionStructure::Grouped {
                "grouped"
            } else {
                "flat"
            }
        })
        .unwrap_or("flat");
    let type_str = sec_opt
        .as_ref()
        .map(|s| {
            if s.view_type == ViewType::Grid {
                "grid"
            } else {
                "list"
            }
        })
        .unwrap_or("list");
    let icon = sec_opt.as_ref().map(|s| s.icon.as_str()).unwrap_or("📚");
    let color = sec_opt
        .as_ref()
        .map(|s| s.color.as_str())
        .unwrap_or("#ff6126");

    if let Some(inp) = dom::input_by_id("section-modal-name") {
        inp.set_value(name);
    }
    set_active_option(
        "#section-modal-structure .structure-option",
        "data-structure",
        struct_str,
    );
    set_active_option("#section-modal-type .type-option", "data-type", type_str);
    set_active_option("#section-modal-emoji .emoji-option", "data-emoji", icon);
    let has_preset_emoji = dom::document()
        .query_selector("#section-modal-emoji .emoji-option.active")
        .ok()
        .flatten()
        .is_some();
    if let Some(cust) = dom::input_by_id("section-modal-emoji-custom") {
        cust.set_value(if has_preset_emoji { "" } else { icon });
    }
    set_active_option("#section-modal-color .color-option", "data-color", color);

    dom::set_hidden("section-modal", false);
    dom::push_back_sentinel();
    dom::focus_id("section-modal-name");
}

fn set_active_option(selector: &str, attr: &str, value: &str) {
    if let Ok(list) = dom::document().query_selector_all(selector) {
        for i in 0..list.length() {
            if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let matched = el.get_attribute(attr).as_deref() == Some(value);
                let _ = if matched {
                    el.class_list().add_1("active")
                } else {
                    el.class_list().remove_1("active")
                };
            }
        }
    }
}

fn get_active_option(selector: &str, attr: &str, default: &str) -> String {
    if let Ok(Some(el)) = dom::document().query_selector(&format!("{selector}.active"))
        && let Some(v) = el.get_attribute(attr)
    {
        return v;
    }
    default.to_string()
}

fn save_section_modal(state: &SharedState) {
    let name = dom::input_by_id("section-modal-name")
        .map(|i| i.value().trim().to_string())
        .unwrap_or_default();
    if name.is_empty() {
        return;
    }
    let struct_str = get_active_option(
        "#section-modal-structure .structure-option",
        "data-structure",
        "flat",
    );
    let type_str = get_active_option("#section-modal-type .type-option", "data-type", "list");
    let custom_emoji = dom::input_by_id("section-modal-emoji-custom")
        .map(|i| i.value().trim().to_string())
        .unwrap_or_default();
    let emoji = if custom_emoji.is_empty() {
        get_active_option("#section-modal-emoji .emoji-option", "data-emoji", "📚")
    } else {
        custom_emoji
    };
    let color = get_active_option(
        "#section-modal-color .color-option",
        "data-color",
        "#ff6126",
    );

    let structure = if struct_str == "grouped" {
        SectionStructure::Grouped
    } else {
        SectionStructure::Flat
    };
    let view_type = if type_str == "grid" {
        ViewType::Grid
    } else {
        ViewType::List
    };
    let now = now_ms() as u64;
    let edit_id = EDITING_SECTION_ID.with(|e| e.borrow_mut().take());

    let open_id = {
        let mut st = state.borrow_mut();
        let lang = st.lang;
        if let Some(eid) = edit_id {
            if let Some(sec) = st.find_section_mut(&eid) {
                sec.name = name;
                sec.view_type = view_type;
                sec.icon = emoji;
                sec.color = color;
                if sec.structure != structure {
                    if structure == SectionStructure::Grouped {
                        let mut items = sec.items.take().unwrap_or_default();
                        for it in &mut items {
                            it.updated_at =
                                models::bump_timestamp(it.updated_at.max(it.created_at), now);
                        }
                        sec.structure = SectionStructure::Grouped;
                        let mut groups = Vec::new();
                        if !items.is_empty() {
                            groups.push(Group {
                                id: models::generate_uid("g", now),
                                name: lang.pick("Genel", "General").to_string(),
                                icon: "📁".to_string(),
                                sort_order: 0,
                                items,
                                created_at: now,
                                updated_at: now,
                                extra: Default::default(),
                            });
                        }
                        sec.groups = Some(groups);
                    } else {
                        let groups = sec.groups.take().unwrap_or_default();
                        let mut flat = Vec::new();
                        for g in groups {
                            for mut it in g.items {
                                it.updated_at =
                                    models::bump_timestamp(it.updated_at.max(it.created_at), now);
                                flat.push(it);
                            }
                        }
                        sec.structure = SectionStructure::Flat;
                        sec.items = Some(flat);
                    }
                }
                sec.updated_at = models::bump_timestamp(sec.updated_at.max(sec.created_at), now);
            }
            eid
        } else {
            let sid = st.uid("s");
            let max_order = st.sections.iter().map(|s| s.sort_order).max().unwrap_or(0);
            let order = if st.sections.is_empty() {
                0
            } else {
                max_order + 1
            };
            st.sections.push(Section {
                id: sid.clone(),
                name,
                structure,
                view_type,
                icon: emoji,
                color,
                sort_order: order,
                hidden: false,
                recovery: None,
                items: if structure == SectionStructure::Flat {
                    Some(Vec::new())
                } else {
                    None
                },
                groups: if structure == SectionStructure::Grouped {
                    Some(Vec::new())
                } else {
                    None
                },
                created_at: now,
                updated_at: now,
                extra: Default::default(),
            });
            sid
        }
    };
    dom::set_hidden("section-modal", true);
    persist_sections_async(state);
    crate::ui::views::open_section(state, &open_id);
}

// ===== 3. Settings Modal (Instant Reactive TR/EN + Theme + Typography) =====

pub fn open_settings_modal(state: &SharedState) {
    let (s, lang, is_desktop, uid) = {
        let st = state.borrow();
        (
            st.settings.clone(),
            st.lang,
            st.is_desktop,
            st.active_uid.clone(),
        )
    };
    set_active_option(
        "#settings-language .type-option",
        "data-set-lang",
        lang.code(),
    );
    set_active_option(
        "#settings-theme .type-option",
        "data-theme",
        if s.theme == Theme::Light {
            "light"
        } else {
            "dark"
        },
    );
    let w_str = match s.editor_width {
        EditorWidth::Narrow => "narrow",
        EditorWidth::Normal => "normal",
        EditorWidth::Wide => "wide",
    };
    set_active_option("#settings-width .type-option", "data-width", w_str);

    if let Some(fs) = dom::input_by_id("settings-font-size") {
        fs.set_value(&s.font_size.to_string());
    }
    dom::set_text("settings-font-label", &format!("{}px", s.font_size));
    if let Some(lh) = dom::input_by_id("settings-line-height") {
        lh.set_value(&s.line_height.to_string());
    }
    dom::set_text(
        "settings-line-label",
        &format!("{:.2}", s.line_height as f64 / 100.0),
    );
    if let Some(sp) = dom::input_by_id("settings-spellcheck") {
        sp.set_checked(s.spellcheck);
    }

    dom::set_hidden("settings-open-backups", !is_desktop);
    let backup_note = if is_desktop {
        let key = uid_scoped_key(crate::state::AUTO_BACKUP_PREFIX, uid.as_deref());
        if vault::KeyValueStorage::get(&WebLocalStorage, &key).is_some() {
            lang.pick(
                "Otomatik yedek: günlük, son 7 kopya tutulur.",
                "Automatic backup: daily, the last 7 copies are kept.",
            )
        } else {
            lang.pick(
                "Otomatik yedek: ilk kopya birazdan alınacak (günlük, son 7 kopya tutulur).",
                "Automatic backup: the first copy is coming soon (daily, the last 7 copies are kept).",
            )
        }
    } else {
        lang.pick(
            "Otomatik yedekleme yalnızca masaüstü uygulamasında çalışır.",
            "Automatic backup only runs in the desktop app.",
        )
    };
    dom::set_text("settings-backup-note", backup_note);
    crate::refresh_pwa_install_ui(state);
    dom::set_hidden("settings-modal", false);
    dom::push_back_sentinel();
}

// ===== 4. Stats Modal =====

pub fn open_stats_modal(state: &SharedState) {
    let (st_val, lang) = {
        let st = state.borrow();
        let hidden_ids: HashSet<String> = st
            .settings
            .hidden_sections
            .iter()
            .filter_map(|(k, v)| if *v { Some(k.clone()) } else { None })
            .collect();
        (
            stats::compute_stats_sections(&st.sections, &hidden_ids),
            st.lang,
        )
    };
    let read_mins = (st_val.words / 200).max(if st_val.words > 0 { 1 } else { 0 });
    let cards = [
        (
            lang.pick("Bölüm", "Sections"),
            st_val.sections.to_string(),
            true,
        ),
        (
            lang.pick("Toplam not", "Total notes"),
            st_val.notes.to_string(),
            true,
        ),
        (
            lang.pick("Grup", "Groups"),
            st_val.groups.to_string(),
            false,
        ),
        (
            lang.pick("Kelime", "Words"),
            st_val.words.to_string(),
            false,
        ),
        (
            lang.pick("Karakter", "Characters"),
            st_val.chars.to_string(),
            false,
        ),
        (
            lang.pick("Görsel", "Images"),
            st_val.images.to_string(),
            false,
        ),
        (
            lang.pick("Toplam okuma", "Total reading"),
            format!("~{}", i18n::fmt_read_min(lang, read_mins)),
            false,
        ),
        (
            lang.pick("Gizli bölüm", "Hidden sections"),
            st_val.hidden.to_string(),
            false,
        ),
    ];
    let html: String = cards
        .into_iter()
        .map(|(lbl, val, acc)| {
            format!(
                r#"<div class="stat-card{}"><div class="stat-val">{}</div><div class="stat-lbl">{}</div></div>"#,
                if acc { " accent" } else { "" },
                escape_html_simple(&val),
                escape_html_simple(lbl)
            )
        })
        .collect();
    dom::set_html("stats-grid", &html);
    let note = if st_val.last_edited > 0 {
        let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(st_val.last_edited as f64));
        let formatted = d
            .to_locale_string(lang.locale(), &wasm_bindgen::JsValue::UNDEFINED)
            .as_string()
            .unwrap_or_default();
        format!(
            "{} {formatted}",
            lang.pick("Son düzenleme:", "Last edited:")
        )
    } else {
        lang.pick("Henüz düzenlenmiş bir not yok.", "No edited notes yet.")
            .to_string()
    };
    dom::set_text("stats-note", &note);
    dom::set_hidden("stats-modal", false);
    dom::push_back_sentinel();
}

// ===== 5. Hidden Sections Modal =====

pub fn open_hidden_modal(state: &SharedState) {
    let (hidden, lang) = {
        let st = state.borrow();
        let list: Vec<(String, String, String)> = st
            .hidden_sections()
            .into_iter()
            .map(|s| (s.id.clone(), s.icon.clone(), s.name.clone()))
            .collect();
        (list, st.lang)
    };
    if let Some(list_el) = dom::by_id("hidden-modal-list") {
        list_el.set_inner_html("");
        if hidden.is_empty() {
            list_el.set_inner_html(&format!(
                r#"<div class="hidden-modal-empty">{}</div>"#,
                escape_html_simple(
                    lang.pick("Şu an gizli bölüm yok.", "No hidden sections right now.")
                )
            ));
        } else {
            let frag = dom::document().create_document_fragment();
            for (sid, icon, name) in hidden {
                let row = dom::create_el("div", "hidden-modal-row");
                let _ = row.set_attribute("data-sid", &sid);
                row.set_inner_html(&format!(
                    r#"<span>{} {}</span><button type="button" class="btn-secondary hidden-unhide-btn" data-sid="{}">{}</button>"#,
                    escape_html_simple(&icon),
                    escape_html_simple(&name),
                    escape_html_simple(&sid),
                    escape_html_simple(lang.pick("Göster", "Show"))
                ));
                let _ = frag.append_child(&row);
            }
            let _ = list_el.append_child(&frag);
        }
    }
    dom::set_hidden("hidden-modal", false);
    dom::push_back_sentinel();
}

// ===== 6. Trash Modal =====

pub fn open_trash_modal(state: &SharedState) {
    let (entries, lang) = {
        let mut st = state.borrow_mut();
        st.prune_old_trash();
        (st.trash.clone(), st.lang)
    };
    if let Some(list_el) = dom::by_id("trash-list") {
        list_el.set_inner_html("");
        if entries.is_empty() {
            list_el.set_inner_html(&format!(
                r#"<div class="empty-state">{}</div>"#,
                escape_html_simple(lang.pick("Geri dönüşüm kutusu boş.", "Trash is empty."))
            ));
        } else {
            let frag = dom::document().create_document_fragment();
            for e in entries {
                let title = e
                    .payload
                    .get("title")
                    .or_else(|| e.payload.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("…");
                let row = dom::create_el("div", "trash-row");
                row.set_inner_html(&format!(
                    r#"<div class="trash-info"><div class="trash-title">{} {}</div><div class="trash-meta">{}</div></div><button type="button" class="btn-secondary trash-restore" data-tid="{}">{}</button>"#,
                    escape_html_simple(&e.section_icon),
                    escape_html_simple(title),
                    escape_html_simple(&e.section_name),
                    escape_html_simple(&e.id),
                    escape_html_simple(lang.pick("Geri yükle", "Restore"))
                ));
                let _ = frag.append_child(&row);
            }
            let _ = list_el.append_child(&frag);
        }
    }
    dom::set_hidden("trash-modal", false);
    dom::push_back_sentinel();
}

// ===== 7. Move Modal =====

pub fn open_move_modal(state: &SharedState) {
    let (count, targets, lang, cur_sid, cur_gid) = {
        let st = state.borrow();
        let mut t = Vec::new();
        for s in st.visible_sections() {
            if s.structure == SectionStructure::Flat {
                t.push((format!("s:{}", s.id), format!("{} {}", s.icon, s.name)));
            } else if let Some(gs) = s.groups.as_ref() {
                for g in gs {
                    t.push((
                        format!("g:{}:{}", s.id, g.id),
                        format!("{} {} / {}", s.icon, s.name, g.name),
                    ));
                }
            }
        }
        (
            st.selected_ids.len(),
            t,
            st.lang,
            st.active_section_id.clone().unwrap_or_default(),
            st.active_group_id.clone(),
        )
    };
    dom::set_text("move-summary", &i18n::fmt_selected(lang, count));
    dom::set_text("move-status", "");
    if let Some(sel) =
        dom::by_id("move-target").and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
    {
        let cur_val = match cur_gid {
            Some(ref g) => format!("g:{cur_sid}:{g}"),
            None => format!("s:{cur_sid}"),
        };
        let mut html = String::new();
        let mut picked = String::new();
        for (val, label) in targets {
            if picked.is_empty() && val != cur_val {
                picked = val.clone();
            }
            html.push_str(&format!(
                r#"<option value="{}">{}</option>"#,
                escape_html_simple(&val),
                escape_html_simple(&label)
            ));
        }
        sel.set_inner_html(&html);
        if !picked.is_empty() {
            sel.set_value(&picked);
        }
    }
    dom::set_hidden("move-modal", false);
    dom::push_back_sentinel();
}

fn confirm_move(state: &SharedState) {
    let target = dom::by_id("move-target")
        .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
        .map(|s| s.value())
        .unwrap_or_default();
    if target.is_empty() {
        return;
    }
    let now = now_ms() as u64;
    let moved_cnt = {
        let mut st = state.borrow_mut();
        let lang = st.lang;
        let Some(src_sid) = st.active_section_id.clone() else {
            return;
        };
        let src_gid = st.active_group_id.clone();
        let cur_val = match src_gid {
            Some(ref g) => format!("g:{src_sid}:{g}"),
            None => format!("s:{src_sid}"),
        };
        if target == cur_val {
            dom::set_text(
                "move-status",
                lang.pick(
                    "Notlar zaten bu konumda.",
                    "Notes are already in this location.",
                ),
            );
            return;
        }
        // Validate target section/group exists BEFORE removing any items from source!
        let parts: Vec<&str> = target.split(':').collect();
        let target_valid = match parts.as_slice() {
            ["s", dst_sid] => st
                .find_section(dst_sid)
                .is_some_and(|s| s.structure == SectionStructure::Flat),
            ["g", dst_sid, dst_gid] => st.find_group(dst_sid, dst_gid).is_some(),
            _ => false,
        };
        if !target_valid {
            dom::set_text(
                "move-status",
                lang.pick("Hedef konum bulunamadı.", "Target location not found."),
            );
            return;
        }

        let sel_ids = st.selected_ids.clone();
        let mut moved = Vec::new();
        if let Some(ref g) = src_gid {
            if let Some(gr) = st.find_group_mut(&src_sid, g) {
                for i in (0..gr.items.len()).rev() {
                    if sel_ids.contains(&gr.items[i].id) {
                        let mut it = gr.items.remove(i);
                        it.updated_at =
                            models::bump_timestamp(it.updated_at.max(it.created_at), now);
                        moved.push(it);
                    }
                }
                if !moved.is_empty() {
                    gr.updated_at = models::bump_timestamp(gr.updated_at.max(gr.created_at), now);
                }
            }
        } else if let Some(s) = st.find_section_mut(&src_sid)
            && let Some(vec) = s.items.as_mut()
        {
            for i in (0..vec.len()).rev() {
                if sel_ids.contains(&vec[i].id) {
                    let mut it = vec.remove(i);
                    it.updated_at = models::bump_timestamp(it.updated_at.max(it.created_at), now);
                    moved.push(it);
                }
            }
            if !moved.is_empty() {
                s.updated_at = models::bump_timestamp(s.updated_at.max(s.created_at), now);
            }
        }
        moved.reverse();
        let cnt = moved.len();
        match parts.as_slice() {
            ["s", dst_sid] => {
                if let Some(s) = st.find_section_mut(dst_sid) {
                    s.items.get_or_insert_with(Vec::new).extend(moved);
                    s.updated_at = models::bump_timestamp(s.updated_at.max(s.created_at), now);
                }
            }
            ["g", dst_sid, dst_gid] => {
                if let Some(g) = st.find_group_mut(dst_sid, dst_gid) {
                    g.items.extend(moved);
                    g.updated_at = models::bump_timestamp(g.updated_at.max(g.created_at), now);
                }
            }
            _ => {}
        }
        st.selected_ids.clear();
        st.last_selected_index = None;
        cnt
    };
    dom::set_hidden("move-modal", true);
    crate::ui::views::exit_selection_mode(state);
    persist_sections_async(state);
    crate::ui::views::render_current_view(state);
    if moved_cnt > 0 {
        let lang = state.borrow().lang;
        show_toast(
            lang.pick("Notlar taşındı", "Notes moved"),
            Some("success"),
            None,
        );
    }
}

// ===== 8. Shares Modals =====

pub fn open_share_send(state: &SharedState, target: ShareTarget) {
    let (summary, lang) = {
        let st = state.borrow();
        let l = st.lang;
        let sum = match &target {
            ShareTarget::Section(sid) => st
                .find_section(sid)
                .map(|s| format!("{} {}", s.icon, s.name))
                .unwrap_or_default(),
            ShareTarget::Group {
                section_id,
                group_id,
            } => st
                .find_group(section_id, group_id)
                .map(|g| format!("{} {}", g.icon, g.name))
                .unwrap_or_default(),
            ShareTarget::Item {
                section_id,
                group_id,
                item_id,
            } => st
                .find_item(section_id, group_id.as_deref(), item_id)
                .map(|i| i.title.clone())
                .unwrap_or_default(),
        };
        (sum, l)
    };
    state.borrow_mut().share_target = Some(target);
    dom::set_text("share-summary", &summary);
    dom::set_text("share-send-status", "");
    if let Some(e) = dom::input_by_id("share-receiver-email") {
        e.set_value("");
    }
    if let Some(m) = dom::textarea_by_id("share-message") {
        m.set_value("");
    }
    dom::set_attr(
        "share-receiver-email",
        "placeholder",
        lang.pick("ornek@example.com", "name@example.com"),
    );
    dom::set_hidden("share-send-modal", false);
    dom::push_back_sentinel();
    dom::focus_id("share-receiver-email");
}

fn send_share_submit(state: &SharedState) {
    let email = dom::input_by_id("share-receiver-email")
        .map(|i| yaznot_core::text::normalize_email(&i.value()))
        .unwrap_or_default();
    let msg = dom::textarea_by_id("share-message")
        .map(|t| t.value().trim().to_string())
        .unwrap_or_default();
    let (cfg, uid, lang, target) = {
        let st = state.borrow();
        (
            st.config.clone(),
            st.active_uid.clone(),
            st.lang,
            st.share_target.clone(),
        )
    };
    if !email.contains('@') {
        dom::set_text(
            "share-send-status",
            lang.pick(
                "Geçerli bir e-posta adresi gir.",
                "Enter a valid email address.",
            ),
        );
        return;
    }
    let (Some(cfg), Some(uid), Some(target)) = (cfg, uid, target) else {
        return;
    };
    let sender_email = vault::list_accounts(&WebLocalStorage, Some(&uid))
        .into_iter()
        .find(|a| a.active)
        .map(|a| a.email)
        .unwrap_or_default();

    let (ctype, content_val) = {
        let st = state.borrow();
        match target {
            ShareTarget::Section(sid) => (
                "section",
                serde_json::to_value(st.find_section(&sid)).unwrap_or(Value::Null),
            ),
            ShareTarget::Group {
                section_id,
                group_id,
            } => (
                "group",
                serde_json::to_value(st.find_group(&section_id, &group_id)).unwrap_or(Value::Null),
            ),
            ShareTarget::Item {
                section_id,
                group_id,
                item_id,
            } => (
                "item",
                serde_json::to_value(st.find_item(&section_id, group_id.as_deref(), &item_id))
                    .unwrap_or(Value::Null),
            ),
        }
    };
    let content_data = json!({
        "_share_meta": { "senderEmail": sender_email, "sentAt": now_ms() as u64 },
        "content": content_val
    });
    dom::set_text(
        "share-send-status",
        lang.pick("Gönderiliyor...", "Sending..."),
    );
    let st_c = state.clone();
    spawn_local(async move {
        let payload = rest::ShareInsertPayload {
            sender_id: &uid,
            receiver_email: &email,
            content_type: ctype,
            content_data: &content_data,
            message: if msg.is_empty() { None } else { Some(&msg) },
            status: "pending",
        };
        match rest::shares_insert(&cfg, &WebLocalStorage, &payload).await {
            Ok(()) => {
                dom::set_text(
                    "share-send-status",
                    lang.pick("Paylaşım gönderildi ✔", "Share sent ✔"),
                );
                let st_hide = st_c.clone();
                let cb = Closure::once_into_js(move || {
                    dom::set_hidden("share-send-modal", true);
                    clear_modal_state(&st_hide, "share-send-modal");
                });
                let _ = dom::window()
                    .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 900);
            }
            Err(e) => {
                let (friendly, _) = crate::state::describe_cloud_auth_error(lang, &e);
                dom::set_text(
                    "share-send-status",
                    &format!("{} {friendly}", lang.pick("Hata:", "Error:")),
                );
            }
        }
    });
}

pub fn open_shares_modal(state: &SharedState) {
    dom::set_hidden("shares-modal", false);
    dom::push_back_sentinel();
    refresh_shares_modal(state);
}

pub fn refresh_shares_modal(state: &SharedState) {
    let (cfg, uid, lang, incoming_tab) = {
        let st = state.borrow();
        (
            st.config.clone(),
            st.active_uid.clone(),
            st.lang,
            st.shares_tab_incoming,
        )
    };
    dom::set_text("shares-status", lang.pick("Yükleniyor…", "Loading…"));
    let (Some(cfg), Some(uid)) = (cfg, uid) else {
        dom::set_text("shares-status", "");
        return;
    };
    let email = vault::list_accounts(&WebLocalStorage, Some(&uid))
        .into_iter()
        .find(|a| a.active)
        .map(|a| a.email)
        .unwrap_or_default();

    let st_c = state.clone();
    spawn_local(async move {
        let store = WebLocalStorage;
        let res = if incoming_tab {
            rest::shares_list_incoming(&cfg, &store, &email).await
        } else {
            rest::shares_list_sent(&cfg, &store, &uid).await
        };
        match res {
            Ok(rows) => {
                let is_still_active_tab = {
                    let mut st = st_c.borrow_mut();
                    if incoming_tab {
                        let pending_cnt = rows.iter().filter(|r| r.status == "pending").count();
                        st.incoming_shares = rows.clone();
                        st.pending_shares_count = pending_cnt;
                    } else {
                        st.sent_shares = rows.clone();
                    }
                    st.shares_tab_incoming == incoming_tab
                };
                if is_still_active_tab {
                    dom::set_text("shares-status", "");
                    render_shares_list(&st_c, &rows, incoming_tab);
                }
                render_sidebar(&st_c);
            }
            Err(_) => {
                if st_c.borrow().shares_tab_incoming == incoming_tab {
                    dom::set_text(
                        "shares-status",
                        lang.pick("Paylaşımlar yüklenemedi.", "Could not load shares."),
                    );
                }
            }
        }
    });
}

fn render_shares_list(state: &SharedState, rows: &[ShareRow], incoming: bool) {
    let lang = state.borrow().lang;
    let Some(list_el) = dom::by_id("shares-list") else {
        return;
    };
    list_el.set_inner_html("");
    if rows.is_empty() {
        list_el.set_inner_html(&format!(
            r#"<div class="empty-state">{}</div>"#,
            escape_html_simple(lang.pick("Henüz paylaşım yok.", "No shares yet."))
        ));
        return;
    }
    let frag = dom::document().create_document_fragment();
    for row in rows {
        let inner = row.content_data.get("content").unwrap_or(&row.content_data);
        let title = inner
            .get("name")
            .or_else(|| inner.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("…");
        let sender_email = row
            .content_data
            .get("_share_meta")
            .and_then(|m| m.get("senderEmail"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let peer_line = if incoming {
            format!("{} {sender_email}", lang.pick("Gönderen:", "From:"))
        } else {
            format!("{} {}", lang.pick("Alıcı:", "To:"), row.receiver_email)
        };
        let status_label = match row.status.as_str() {
            "accepted" => lang.pick("Kabul edildi", "Accepted"),
            "rejected" => lang.pick("Reddedildi", "Declined"),
            _ => lang.pick("Bekliyor", "Pending"),
        };
        let actions_html = if incoming && row.status == "pending" {
            format!(
                r#"<div class="share-card-actions"><button type="button" class="btn-primary share-acc" data-share-id="{}">{}</button><button type="button" class="btn-secondary share-rej" data-share-id="{}">{}</button></div>"#,
                escape_html_simple(&row.id),
                escape_html_simple(lang.pick("Kabul et", "Accept")),
                escape_html_simple(&row.id),
                escape_html_simple(lang.pick("Reddet", "Decline"))
            )
        } else {
            String::new()
        };
        let card = dom::create_el("div", "share-card");
        card.set_inner_html(&format!(
            r#"<div class="share-card-head"><span class="share-card-name">{}</span><span class="share-status share-status-{}">{status_label}</span></div><div class="share-card-meta">{}</div>{actions_html}"#,
            escape_html_simple(title),
            escape_html_simple(&row.status),
            escape_html_simple(&peer_line),
        ));
        let _ = frag.append_child(&card);
    }
    let _ = list_el.append_child(&frag);
}

fn accept_share(state: &SharedState, row: ShareRow) {
    let (cfg, lang) = {
        let st = state.borrow();
        (st.config.clone(), st.lang)
    };
    let Some(cfg) = cfg else { return };
    let st_c = state.clone();
    spawn_local(async move {
        if rest::shares_update_status(&cfg, &WebLocalStorage, &row.id, "accepted")
            .await
            .is_err()
        {
            show_toast(
                lang.pick(
                    "İnternet bağlantısı gerekli. Tekrar dene.",
                    "Internet connection required. Try again.",
                ),
                Some("warning"),
                None,
            );
            return;
        }
        let now = now_ms() as u64;
        let inner = row
            .content_data
            .get("content")
            .cloned()
            .unwrap_or(row.content_data);
        let new_sec: Option<Section> = match row.content_type.as_str() {
            "section" => serde_json::from_value::<Section>(inner)
                .ok()
                .map(|s| models::clone_section_fresh(&s, now)),
            "group" => serde_json::from_value::<Group>(inner).ok().map(|mut g| {
                g.id = models::generate_uid("g", now);
                for it in g.items.iter_mut() {
                    it.id = models::generate_uid("i", now);
                }
                Section {
                    id: models::generate_uid("s", now),
                    name: g.name.clone(),
                    structure: SectionStructure::Grouped,
                    view_type: ViewType::List,
                    icon: "📥".to_string(),
                    color: "#4f9dff".to_string(),
                    sort_order: 0,
                    groups: Some(vec![g]),
                    created_at: now,
                    updated_at: now,
                    ..Default::default()
                }
            }),
            "item" => serde_json::from_value::<Item>(inner).ok().map(|mut it| {
                it.id = models::generate_uid("i", now);
                Section {
                    id: models::generate_uid("s", now),
                    name: it.title.clone(),
                    structure: SectionStructure::Flat,
                    view_type: ViewType::List,
                    icon: "📥".to_string(),
                    color: "#4f9dff".to_string(),
                    sort_order: 0,
                    items: Some(vec![it]),
                    created_at: now,
                    updated_at: now,
                    ..Default::default()
                }
            }),
            _ => None,
        };
        if let Some(mut sec) = new_sec {
            let max_order = st_c
                .borrow()
                .sections
                .iter()
                .map(|s| s.sort_order)
                .max()
                .unwrap_or(0);
            sec.sort_order = max_order + 1;
            sec.ensure_normalized(sec.sort_order);
            st_c.borrow_mut().sections.push(sec);
            persist_sections_async(&st_c);
            render_sidebar(&st_c);
            crate::ui::views::render_current_view(&st_c);
        }
        refresh_shares_modal(&st_c);
    });
}

fn reject_share(state: &SharedState, share_id: String) {
    let cfg = state.borrow().config.clone();
    let Some(cfg) = cfg else { return };
    let st_c = state.clone();
    spawn_local(async move {
        let _ = rest::shares_update_status(&cfg, &WebLocalStorage, &share_id, "rejected").await;
        refresh_shares_modal(&st_c);
    });
}

// ===== 9. Import (TXT / MD / Pure-Rust lopdf PDF!) =====

pub fn start_import_flow(state: &SharedState) {
    let (sid, gid, lang, is_desktop) = {
        let st = state.borrow();
        (
            st.active_section_id.clone(),
            st.active_group_id.clone(),
            st.lang,
            st.is_desktop,
        )
    };
    let Some(sid) = sid else { return };
    let input = dom::create_el("input", "hidden");
    let Ok(inp) = input.clone().dyn_into::<HtmlInputElement>() else {
        return;
    };
    inp.set_type("file");
    inp.set_accept(".txt,.md,.markdown,.mdown,.pdf,text/plain,text/markdown,application/pdf");
    let _ = dom::body().append_child(&input);

    let st_c = state.clone();
    let inp_c = inp.clone();
    let el_rm = input.clone();
    let inp_can = inp.clone();
    let el_rm_can = input.clone();
    let cb = Closure::once_into_js(move || {
        el_rm.remove();
        let Some(files) = inp_c.files() else { return };
        let Some(file) = files.get(0) else { return };
        let fname = file.name();
        let ext = fname.rsplit('.').next().unwrap_or("").to_lowercase();
        let base_title = fname
            .rsplit_once('.')
            .map(|(a, _)| a.to_string())
            .unwrap_or_else(|| fname.clone());
        let Ok(reader) = FileReader::new() else {
            return;
        };
        let r2 = reader.clone();
        let st_r = st_c.clone();
        let sid_r = sid.clone();
        let gid_r = gid.clone();
        let is_pdf = ext == "pdf";
        let is_md = matches!(ext.as_str(), "md" | "markdown" | "mdown");
        let on_load = Closure::once_into_js(move || {
            let Ok(res) = r2.result() else { return };
            if is_pdf {
                let u8arr = js_sys::Uint8Array::new(&res);
                let mut bytes = vec![0u8; u8arr.length() as usize];
                u8arr.copy_to(&mut bytes);
                let st_pdf = st_r.clone();
                let sid_pdf = sid_r.clone();
                let gid_pdf = gid_r.clone();
                let title_pdf = base_title.clone();
                spawn_local(async move {
                    let extracted = if is_desktop {
                        match native_bridge::extract_pdf_text(&bytes).await {
                            Ok(v) if v.is_string() => {
                                Ok(v.as_str().unwrap_or_default().to_string())
                            }
                            _ => extract_pdf_fallback(&bytes),
                        }
                    } else {
                        extract_pdf_fallback(&bytes)
                    };
                    match extracted {
                        Ok(txt) if !txt.trim().is_empty() => {
                            let html = text_to_html(&txt);
                            let preview_html = format!(
                                "<pre>{}</pre>",
                                escape_html_simple(&txt.chars().take(1500).collect::<String>())
                            );
                            st_pdf.borrow_mut().pending_import = Some(PendingImport {
                                html,
                                section_id: sid_pdf,
                                group_id: gid_pdf,
                            });
                            if let Some(ti) = dom::input_by_id("import-title") {
                                ti.set_value(&title_pdf);
                            }
                            if let Some(pv) = dom::by_id("import-preview") {
                                pv.set_class_name("import-preview");
                                pv.set_inner_html(&preview_html);
                            }
                            dom::set_text(
                                "import-status",
                                lang.pick(
                                    "PDF metni düz metin olarak aktarılacak.",
                                    "PDF text will be imported as plain text.",
                                ),
                            );
                            dom::set_hidden("import-modal", false);
                            dom::push_back_sentinel();
                        }
                        Ok(_) => {
                            show_toast(
                                lang.pick("Bu PDF'de çıkarılabilir metin bulunamadı (taranmış görüntü olabilir).", "No extractable text in this PDF (it may be a scan)."),
                                Some("warning"),
                                None,
                            );
                        }
                        Err(e) => {
                            show_toast(
                                &format!(
                                    "{} {e}",
                                    lang.pick("PDF okunamadı:", "Could not read the PDF:")
                                ),
                                Some("danger"),
                                None,
                            );
                        }
                    }
                });
                return;
            }
            let text = res.as_string().unwrap_or_default();
            let (html, preview_html) = if is_md {
                let h = sanitize_html(&markdown_to_html(&text, LineJoinMode::Br));
                (h.clone(), h)
            } else {
                let h = text_to_html(&text);
                let p = format!(
                    "<pre>{}</pre>",
                    escape_html_simple(&text.chars().take(1500).collect::<String>())
                );
                (h, p)
            };
            st_r.borrow_mut().pending_import = Some(PendingImport {
                html,
                section_id: sid_r,
                group_id: gid_r,
            });
            if let Some(ti) = dom::input_by_id("import-title") {
                ti.set_value(&base_title);
            }
            if let Some(pv) = dom::by_id("import-preview") {
                pv.set_class_name(if is_md {
                    "import-preview rendered"
                } else {
                    "import-preview"
                });
                pv.set_inner_html(&preview_html);
            }
            dom::set_text(
                "import-status",
                if is_md {
                    lang.pick(
                        "Markdown biçimi korunarak aktarılacak.",
                        "Markdown formatting will be preserved.",
                    )
                } else {
                    ""
                },
            );
            dom::set_hidden("import-modal", false);
            dom::push_back_sentinel();
        });
        reader.set_onload(Some(on_load.unchecked_ref()));
        if is_pdf {
            let _ = reader.read_as_array_buffer(&file);
        } else {
            let _ = reader.read_as_text_with_label(&file, "utf-8");
        }
    });
    inp.set_onchange(Some(cb.unchecked_ref()));
    let cancel_cb = Closure::once_into_js(move || {
        inp_can.set_onchange(None);
        el_rm_can.remove();
    });
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_once(true);
    let _ = inp.add_event_listener_with_callback_and_add_event_listener_options(
        "cancel",
        cancel_cb.unchecked_ref(),
        &opts,
    );
    inp.click();
}

fn confirm_import(state: &SharedState) {
    let default_title = state.borrow().lang.pick("Başlıksız", "Untitled");
    let title = dom::input_by_id("import-title")
        .map(|i| i.value().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_title.to_string());
    let pending = state.borrow_mut().pending_import.take();
    dom::set_hidden("import-modal", true);
    let Some(imp) = pending else { return };
    let now = now_ms() as u64;
    let iid = state.borrow().uid("i");
    {
        let mut st = state.borrow_mut();
        let item = Item {
            id: iid.clone(),
            title,
            content: imp.html,
            images: Vec::new(),
            created_at: now,
            updated_at: now,
            extra: Default::default(),
        };
        if let Some(ref gid) = imp.group_id {
            if let Some(g) = st.find_group_mut(&imp.section_id, gid) {
                g.items.push(item);
                g.updated_at = models::bump_timestamp(g.updated_at.max(g.created_at), now);
            }
        } else if let Some(s) = st.find_section_mut(&imp.section_id) {
            s.items.get_or_insert_with(Vec::new).push(item);
            s.updated_at = models::bump_timestamp(s.updated_at.max(s.created_at), now);
        }
    }
    persist_sections_async(state);
    crate::ui::editor::open_item_editor(state, &imp.section_id, imp.group_id.as_deref(), &iid);
}

// ===== 10. Export Section / Group & Backup / Restore =====

pub fn export_section_md(state: &SharedState, sec_id: &str) {
    let (title, md, lang) = {
        let st = state.borrow();
        let Some(sec) = st.find_section(sec_id) else {
            return;
        };
        let mut out = format!("# {} {}\n\n", sec.icon, sec.name);
        if sec.structure == SectionStructure::Grouped {
            if let Some(gs) = sec.groups.as_ref() {
                for g in gs {
                    out.push_str(&format!("## {}\n\n", g.name));
                    for it in &g.items {
                        out.push_str(&format!(
                            "### {}\n\n{}\n\n",
                            it.title,
                            html_to_markdown(&it.content)
                        ));
                    }
                }
            }
        } else if let Some(its) = sec.items.as_ref() {
            for it in its {
                out.push_str(&format!(
                    "## {}\n\n{}\n\n",
                    it.title,
                    html_to_markdown(&it.content)
                ));
            }
        }
        (sec.name.clone(), out, st.lang)
    };
    spawn_local(async move {
        let res = if native_bridge::is_available() {
            native_bridge::save_text_file(&title, &md, "md").await
        } else {
            native_bridge::download_blob_text(
                &md,
                &format!(
                    "{}.md",
                    yaznot_core::text::sanitize_file_name_with_fallback(
                        &title,
                        lang.pick("belge", "document")
                    )
                ),
                "text/markdown;charset=utf-8",
            )
        };
        if let Ok(v) = res
            && v.get("ok").and_then(|b| b.as_bool()) == Some(true)
        {
            show_toast(
                lang.pick("Markdown olarak dışa aktarıldı", "Exported as Markdown"),
                Some("success"),
                None,
            );
        }
    });
}

pub fn export_group_md(state: &SharedState, sec_id: &str, grp_id: &str) {
    let (title, md, lang) = {
        let st = state.borrow();
        let Some(sec) = st.find_section(sec_id) else {
            return;
        };
        let Some(grp) = st.find_group(sec_id, grp_id) else {
            return;
        };
        let mut out = format!("# {} {}\n\n## {}\n\n", sec.icon, sec.name, grp.name);
        for it in &grp.items {
            out.push_str(&format!(
                "### {}\n\n{}\n\n",
                it.title,
                html_to_markdown(&it.content)
            ));
        }
        (format!("{} - {}", sec.name, grp.name), out, st.lang)
    };
    spawn_local(async move {
        let res = if native_bridge::is_available() {
            native_bridge::save_text_file(&title, &md, "md").await
        } else {
            native_bridge::download_blob_text(
                &md,
                &format!(
                    "{}.md",
                    yaznot_core::text::sanitize_file_name_with_fallback(
                        &title,
                        lang.pick("belge", "document")
                    )
                ),
                "text/markdown;charset=utf-8",
            )
        };
        if let Ok(v) = res
            && v.get("ok").and_then(|b| b.as_bool()) == Some(true)
        {
            show_toast(
                lang.pick("Markdown olarak dışa aktarıldı", "Exported as Markdown"),
                Some("success"),
                None,
            );
        }
    });
}

pub fn export_backup(state: &SharedState) {
    let (payload, lang) = {
        let st = state.borrow();
        (
            BackupPayload {
                yaznot_version: "1.0.0".to_string(),
                exported_at: yaznot_cloud::js_err::iso_now(),
                account_uid: st.active_uid.clone(),
                sections: st.sections.clone(),
                settings: st.settings.clone(),
            },
            st.lang,
        )
    };
    spawn_local(async move {
        let res = if native_bridge::is_available() {
            native_bridge::export_backup(&payload).await
        } else {
            native_bridge::download_json(
                &payload,
                lang.pick("yaznot-yedek.json", "yaznot-backup.json"),
            )
        };
        if let Ok(v) = res
            && v.get("ok").and_then(|b| b.as_bool()) == Some(true)
        {
            show_toast(
                lang.pick("Yedek oluşturuldu", "Backup created"),
                Some("success"),
                None,
            );
        }
    });
}

pub fn import_backup_flow(state: &SharedState) {
    let lang = state.borrow().lang;
    if native_bridge::is_available() {
        let st_c = state.clone();
        spawn_local(async move {
            if let Ok(val) = native_bridge::import_backup(None).await
                && val.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && let Some(data) = val.get("data")
            {
                let fname = val
                    .get("fileName")
                    .and_then(|v| v.as_str())
                    .unwrap_or_else(|| lang.pick("yedek.json", "backup.json"));
                open_restore_from_value(&st_c, data, fname);
            }
        });
        return;
    }
    let input = dom::create_el("input", "hidden");
    let Ok(inp) = input.clone().dyn_into::<HtmlInputElement>() else {
        return;
    };
    inp.set_type("file");
    inp.set_accept(".json,application/json");
    let _ = dom::body().append_child(&input);
    let st_c = state.clone();
    let inp_c = inp.clone();
    let el_rm = input.clone();
    let inp_can = inp.clone();
    let el_rm_can = input.clone();
    let cb = Closure::once_into_js(move || {
        el_rm.remove();
        let Some(files) = inp_c.files() else { return };
        let Some(file) = files.get(0) else { return };
        let fname = file.name();
        let Ok(reader) = FileReader::new() else {
            return;
        };
        let r2 = reader.clone();
        let st_r = st_c.clone();
        let on_load = Closure::once_into_js(move || {
            let raw = r2
                .result()
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default();
            let trimmed = raw.trim_start_matches('\u{FEFF}');
            match serde_json::from_str::<Value>(trimmed) {
                Ok(data) => open_restore_from_value(&st_r, &data, &fname),
                Err(e) => show_toast(
                    &format!("{} {e}", lang.pick("Geçersiz yedek:", "Invalid backup:")),
                    Some("danger"),
                    None,
                ),
            }
        });
        reader.set_onload(Some(on_load.unchecked_ref()));
        let _ = reader.read_as_text_with_label(&file, "utf-8");
    });
    inp.set_onchange(Some(cb.unchecked_ref()));
    let cancel_cb = Closure::once_into_js(move || {
        inp_can.set_onchange(None);
        el_rm_can.remove();
    });
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_once(true);
    let _ = inp.add_event_listener_with_callback_and_add_event_listener_options(
        "cancel",
        cancel_cb.unchecked_ref(),
        &opts,
    );
    inp.click();
}

fn open_restore_from_value(state: &SharedState, data: &Value, fname: &str) {
    let lang = state.borrow().lang;
    let secs: Vec<Section> = data
        .get("sections")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    if secs.is_empty() {
        show_toast(
            lang.pick(
                "Bu yedekte içe aktarılacak bölüm bulunamadı.",
                "No sections found in this backup.",
            ),
            Some("warning"),
            None,
        );
        return;
    }
    let settings: Option<Settings> = data
        .get("settings")
        .and_then(|v| serde_json::from_value(v.clone()).ok());
    let note_cnt: usize = secs.iter().map(Section::note_count).sum();
    dom::set_text(
        "restore-summary",
        &format!(
            "{fname} · {} · {}",
            i18n::fmt_sections(lang, secs.len()),
            i18n::fmt_notes(lang, note_cnt),
        ),
    );
    if let Ok(Some(merge_radio)) =
        dom::document().query_selector("input[name=\"restore-mode\"][value=\"merge\"]")
        && let Ok(inp) = merge_radio.dyn_into::<HtmlInputElement>()
    {
        inp.set_checked(true);
    }
    update_restore_mode_ui(lang, false);
    state.borrow_mut().pending_restore = Some(PendingRestore {
        sections: secs,
        settings,
    });
    dom::set_hidden("restore-modal", false);
    dom::push_back_sentinel();
}

fn update_restore_mode_ui(lang: Lang, replace: bool) {
    dom::set_text(
        "restore-confirm",
        if replace {
            lang.pick(
                "Mevcut Verileri Sil ve Yükle",
                "Delete existing data and restore",
            )
        } else {
            lang.pick("Üzerine Ekle", "Add to existing")
        },
    );
    dom::set_text(
        "restore-effect",
        if replace {
            lang.pick(
                "Dikkat: Mevcut tüm bölüm, not ve geri dönüşüm kutusu silinecek.",
                "Warning: All existing sections, notes, and trash will be deleted.",
            )
        } else {
            lang.pick(
                "Mevcut notların korunur; yedekteki bölümler yeni bölüm olarak eklenir.",
                "Existing notes are kept; backup sections are added as new sections.",
            )
        },
    );
}

fn confirm_restore(state: &SharedState) {
    let replace = dom::document()
        .query_selector("input[name=\"restore-mode\"]:checked")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        .is_some_and(|i| i.value() == "replace");
    let (lang, has_pending, has_existing, busy) = {
        let st = state.borrow();
        (
            st.lang,
            st.pending_restore.is_some(),
            !st.sections.is_empty(),
            st.restore_busy,
        )
    };
    if !has_pending || busy {
        return;
    }
    let apply_now = move |st_c: SharedState| {
        let Some(res) = st_c.borrow_mut().pending_restore.take() else {
            return;
        };
        st_c.borrow_mut().restore_busy = true;
        let now = now_ms() as u64;
        {
            let mut st = st_c.borrow_mut();
            let next_secs = models::apply_backup_restore(&st.sections, &res.sections, replace, now);
            st.sections = next_secs;
            if replace {
                st.trash.clear();
                st.persist_trash();
                st.sections_force_replace = true;
                if let Some(ns) = res.settings {
                    st.settings.hidden_sections = ns.hidden_sections;
                    st.settings.sidebar_hidden = ns.sidebar_hidden;
                    st.persist_settings();
                }
            }
            st.normalize_all();
            st.active_section_id = st.visible_sections().first().map(|s| s.id.clone());
            st.active_group_id = None;
            st.active_item_id = None;
            st.active_view = if st.active_section_id.is_some() {
                ActiveView::Section
            } else {
                ActiveView::Empty
            };
            st.restore_busy = false;
        }
        dom::set_hidden("restore-modal", true);
        persist_sections_async(&st_c);
        render_sidebar(&st_c);
        crate::ui::views::render_current_view(&st_c);
        show_toast(
            lang.pick("Yedek geri yüklendi.", "Backup restored."),
            Some("success"),
            None,
        );
    };

    if replace && has_existing {
        let st_c = state.clone();
        show_confirm(
            lang,
            lang.pick("Mevcut Notları Değiştir", "Replace existing notes"),
            lang.pick(
                "Bu hesaptaki tüm bölüm ve notlar silinip yedekteki içerik yüklenecek. Devam edilsin mi?",
                "All sections and notes in this account will be deleted and the backup will be loaded. Continue?",
            ),
            lang.pick("Mevcut Verileri Sil ve Yükle", "Delete existing data and restore"),
            true,
            move || apply_now(st_c),
        );
    } else {
        apply_now(state.clone());
    }
}

// ===== 11. Guide Modal =====

pub fn open_guide(state: &SharedState, welcome: bool) {
    let lang = state.borrow().lang;
    let sections = guide::parse_guide(lang);
    let mut toc_html = String::new();
    let mut body_html = String::new();

    for (idx, sec) in sections.iter().enumerate() {
        let id = format!("guide-sec-{}", sec.id);
        toc_html.push_str(&format!(
            r#"<button type="button" class="guide-toc-btn{}" data-target="{id}">{}</button>"#,
            if idx == 0 { " active" } else { "" },
            escape_html_simple(&sec.title)
        ));
        body_html.push_str(&format!(
            r#"<section class="guide-section" id="{id}"><h2>{}</h2>{}</section>"#,
            escape_html_simple(&sec.title),
            sec.html
        ));
    }
    dom::set_html("guide-toc", &toc_html);
    dom::set_html("guide-body", &body_html);
    if welcome {
        dom::set_html(
            "guide-welcome",
            lang.pick(
                "<strong>YazNot 1.0'a hoş geldin.</strong> <span>Kılavuz bir kez açıldı; dilediğin zaman sağ alttaki <b>?</b> düğmesinden yeniden okuyabilirsin.</span>",
                "<strong>Welcome to YazNot 1.0.</strong> <span>The guide opened once; you can reopen it any time from the <b>?</b> button at the bottom right.</span>",
            ),
        );
        dom::set_hidden("guide-welcome", false);
    } else {
        dom::set_hidden("guide-welcome", true);
    }

    dom::set_hidden("guide-modal", false);
    dom::toggle_body_class("guide-open", true);
    dom::push_back_sentinel();
}

pub fn maybe_open_first_run_guide(state: &SharedState) {
    let uid = state.borrow().active_uid.clone();
    let key = uid_scoped_key(GUIDE_SEEN_PREFIX, uid.as_deref());
    let store = WebLocalStorage;
    if vault::KeyValueStorage::get(&store, &key).is_some() {
        return;
    }
    vault::KeyValueStorage::set(&store, &key, &(now_ms() as u64).to_string());
    let st_c = state.clone();
    let cb = Closure::once_into_js(move || open_guide(&st_c, true));
    let _ = dom::window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 700);
}

pub fn setup_modals_events(state: &SharedState) {
    // Delegated hidden-sections unhide buttons
    if let Some(hl) = dom::by_id("hidden-modal-list") {
        let st_u = state.clone();
        dom::on_event(hl.as_ref(), "click", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".hidden-unhide-btn[data-sid]")
                && let Some(id_u) = btn.get_attribute("data-sid")
            {
                {
                    let mut st = st_u.borrow_mut();
                    st.settings.hidden_sections.remove(&id_u);
                    if let Some(s) = st.find_section_mut(&id_u) {
                        s.hidden = false;
                        s.updated_at =
                            models::bump_timestamp(s.updated_at.max(s.created_at), now_ms());
                    }
                    st.persist_settings();
                }
                persist_sections_async(&st_u);
                render_sidebar(&st_u);
                open_hidden_modal(&st_u);
            }
        });
    }

    // Delegated trash restore buttons
    if let Some(tl) = dom::by_id("trash-list") {
        let st_r = state.clone();
        dom::on_event(tl.as_ref(), "click", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".trash-restore[data-tid]")
                && let Some(eid) = btn.get_attribute("data-tid")
            {
                let lang = st_r.borrow().lang;
                let ok = crate::ui::shell::undo_trash_by_id(&st_r, &eid);
                open_trash_modal(&st_r);
                if ok {
                    show_toast(
                        lang.pick("Geri yüklendi.", "Restored."),
                        Some("success"),
                        None,
                    );
                } else {
                    show_toast(
                        lang.pick("Bu öğe geri yüklenemedi.", "Could not restore this item."),
                        Some("warning"),
                        None,
                    );
                }
            }
        });
    }

    // Delegated incoming shares accept/decline buttons
    if let Some(sl) = dom::by_id("shares-list") {
        let st_sh = state.clone();
        dom::on_event(sl.as_ref(), "click", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".share-acc[data-share-id]")
                && let Some(sid) = btn.get_attribute("data-share-id")
            {
                let row_opt = st_sh
                    .borrow()
                    .incoming_shares
                    .iter()
                    .find(|r| r.id == sid)
                    .cloned();
                if let Some(row) = row_opt {
                    accept_share(&st_sh, row);
                }
            } else if let Some(btn) = dom::event_closest(&e, ".share-rej[data-share-id]")
                && let Some(sid) = btn.get_attribute("data-share-id")
            {
                reject_share(&st_sh, sid);
            }
        });
    }

    // Delegated guide TOC navigation
    if let Some(toc) = dom::by_id("guide-toc") {
        dom::on_event(toc.as_ref(), "click", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".guide-toc-btn[data-target]")
                && let Some(target) = btn.get_attribute("data-target")
            {
                if let Ok(all) = dom::document().query_selector_all("#guide-toc .guide-toc-btn") {
                    for j in 0..all.length() {
                        if let Some(o) = all.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                            let _ = o.class_list().remove_1("active");
                        }
                    }
                }
                let _ = btn.class_list().add_1("active");
                if let Some(t) = dom::html_by_id(&target)
                    && let Some(gb) = dom::html_by_id("guide-body")
                {
                    gb.set_scroll_top((t.offset_top() - 6).max(0));
                }
            }
        });
    }

    // Generic prompt
    let st_pc = state.clone();
    dom::on_click_id("modal-cancel", move |_| {
        dom::set_hidden("modal", true);
        clear_modal_state(&st_pc, "modal");
    });
    let st_p = state.clone();
    dom::on_click_id("modal-save", move |_| submit_prompt(&st_p));
    let st_pk = state.clone();
    if let Some(inp) = dom::by_id("modal-input") {
        dom::on_event(inp.as_ref(), "keydown", move |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>()
                && ke.key() == "Enter"
            {
                submit_prompt(&st_pk);
            }
        });
    }

    // Section modal pickers + custom emoji sync + Enter submit
    for (sel, cls) in [
        ("#section-modal-structure .structure-option", "active"),
        ("#section-modal-type .type-option", "active"),
        ("#section-modal-emoji .emoji-option", "active"),
        ("#section-modal-color .color-option", "active"),
    ] {
        let is_emoji_picker = sel.starts_with("#section-modal-emoji");
        if let Ok(list) = dom::document().query_selector_all(sel) {
            for i in 0..list.length() {
                if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                    let s_sel = sel.to_string();
                    let el_c = el.clone();
                    dom::on_event(el.as_ref(), "click", move |_| {
                        if let Ok(all) = dom::document().query_selector_all(&s_sel) {
                            for j in 0..all.length() {
                                if let Some(o) =
                                    all.item(j).and_then(|n| n.dyn_into::<Element>().ok())
                                {
                                    let _ = o.class_list().remove_1(cls);
                                }
                            }
                        }
                        let _ = el_c.class_list().add_1(cls);
                        if is_emoji_picker
                            && let Some(cust) = dom::input_by_id("section-modal-emoji-custom")
                        {
                            cust.set_value("");
                        }
                    });
                }
            }
        }
    }
    if let Some(cust) = dom::by_id("section-modal-emoji-custom") {
        let cust_ref = cust.clone();
        dom::on_event(cust.as_ref(), "input", move |_| {
            let has_val = cust_ref
                .clone()
                .dyn_into::<HtmlInputElement>()
                .is_ok_and(|i| !i.value().trim().is_empty());
            if has_val
                && let Ok(all) =
                    dom::document().query_selector_all("#section-modal-emoji .emoji-option")
            {
                for j in 0..all.length() {
                    if let Some(o) = all.item(j).and_then(|n| n.dyn_into::<Element>().ok()) {
                        let _ = o.class_list().remove_1("active");
                    }
                }
            }
        });
        let st_ek = state.clone();
        dom::on_event(cust.as_ref(), "keydown", move |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>()
                && ke.key() == "Enter"
            {
                ke.prevent_default();
                save_section_modal(&st_ek);
            }
        });
    }
    if let Some(sname) = dom::by_id("section-modal-name") {
        let st_sk = state.clone();
        dom::on_event(sname.as_ref(), "keydown", move |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>()
                && ke.key() == "Enter"
            {
                ke.prevent_default();
                save_section_modal(&st_sk);
            }
        });
    }
    let st_smc = state.clone();
    dom::on_click_id("section-modal-cancel", move |_| {
        dom::set_hidden("section-modal", true);
        clear_modal_state(&st_smc, "section-modal");
    });
    let st_sm = state.clone();
    dom::on_click_id("section-modal-save", move |_| save_section_modal(&st_sm));

    // Settings modal — instant reactive changes
    dom::on_click_id("settings-close", |_| {
        dom::set_hidden("settings-modal", true)
    });
    dom::on_click_id("settings-open-backups", |_| {
        spawn_local(async {
            let _ = native_bridge::open_backups_folder().await;
        });
    });
    for (id, code) in [("set-lang-tr", "tr"), ("set-lang-en", "en")] {
        let st_l = state.clone();
        dom::on_click_id(id, move |_| {
            let next = Lang::from_code(code);
            vault::KeyValueStorage::set(&WebLocalStorage, LANG_KEY, next.code());
            st_l.borrow_mut().lang = next;
            crate::ui::shell::apply_lang(next);
            crate::ui::shell::update_sync_indicator(&st_l);
            crate::refresh_pwa_install_ui(&st_l);
            crate::ui::editor::refresh_open_editor_lang(&st_l);
            open_settings_modal(&st_l);
            render_sidebar(&st_l);
            crate::ui::views::render_current_view(&st_l);
        });
    }
    for (id, th) in [
        ("opt-theme-dark", Theme::Dark),
        ("opt-theme-light", Theme::Light),
    ] {
        let st_t = state.clone();
        dom::on_click_id(id, move |_| {
            let s = {
                let mut st = st_t.borrow_mut();
                st.settings.theme = th;
                st.persist_settings();
                st.settings.clone()
            };
            theme::apply_settings(&s);
            open_settings_modal(&st_t);
        });
    }
    for (id, w) in [
        ("opt-w-narrow", EditorWidth::Narrow),
        ("opt-w-normal", EditorWidth::Normal),
        ("opt-w-wide", EditorWidth::Wide),
    ] {
        let st_w = state.clone();
        dom::on_click_id(id, move |_| {
            let s = {
                let mut st = st_w.borrow_mut();
                st.settings.editor_width = w;
                st.persist_settings();
                st.settings.clone()
            };
            theme::apply_settings(&s);
            open_settings_modal(&st_w);
        });
    }
    if let Some(fs) = dom::by_id("settings-font-size") {
        let st_f = state.clone();
        dom::on_event(fs.as_ref(), "input", move |_| {
            if let Some(inp) = dom::input_by_id("settings-font-size")
                && let Ok(v) = inp.value().parse::<u16>()
            {
                dom::set_text("settings-font-label", &format!("{v}px"));
                let mut st = st_f.borrow_mut();
                st.settings.font_size = v;
                theme::apply_settings(&st.settings);
            }
        });
        let st_fc = state.clone();
        dom::on_event(fs.as_ref(), "change", move |_| {
            st_fc.borrow().persist_settings()
        });
    }
    if let Some(lh) = dom::by_id("settings-line-height") {
        let st_l = state.clone();
        dom::on_event(lh.as_ref(), "input", move |_| {
            if let Some(inp) = dom::input_by_id("settings-line-height")
                && let Ok(v) = inp.value().parse::<u16>()
            {
                dom::set_text("settings-line-label", &format!("{:.2}", v as f64 / 100.0));
                let mut st = st_l.borrow_mut();
                st.settings.line_height = v;
                theme::apply_settings(&st.settings);
            }
        });
        let st_lc = state.clone();
        dom::on_event(lh.as_ref(), "change", move |_| {
            st_lc.borrow().persist_settings()
        });
    }
    if let Some(sp) = dom::by_id("settings-spellcheck") {
        let st_sp = state.clone();
        dom::on_event(sp.as_ref(), "change", move |_| {
            if let Some(inp) = dom::input_by_id("settings-spellcheck") {
                let mut st = st_sp.borrow_mut();
                st.settings.spellcheck = inp.checked();
                st.persist_settings();
                theme::apply_settings(&st.settings);
            }
        });
    }

    // Other modals
    let st_stat_c = state.clone();
    dom::on_click_id("stats-close", move |_| {
        dom::set_hidden("stats-modal", true);
        clear_modal_state(&st_stat_c, "stats-modal");
    });
    dom::on_click_id("hidden-modal-close", |_| {
        dom::set_hidden("hidden-modal", true)
    });
    let st_trc = state.clone();
    dom::on_click_id("trash-close", move |_| {
        dom::set_hidden("trash-modal", true);
        clear_modal_state(&st_trc, "trash-modal");
    });
    let st_te = state.clone();
    dom::on_click_id("trash-empty", move |_| {
        let lang = st_te.borrow().lang;
        let st_ok = st_te.clone();
        show_confirm(
            lang,
            lang.pick("Geri dönüşüm kutusunu boşalt", "Empty trash"),
            lang.pick(
                "Bu işlem geri alınamaz; 30 günlük bekleme süresi atlanır.",
                "This cannot be undone; the 30-day wait is skipped.",
            ),
            lang.pick("Kalıcı olarak sil", "Delete permanently"),
            true,
            move || {
                {
                    let mut st = st_ok.borrow_mut();
                    st.trash.clear();
                    st.persist_trash();
                }
                dom::set_hidden("trash-modal", true);
                render_sidebar(&st_ok);
                show_toast(
                    lang.pick("Geri dönüşüm kutusu boşaltıldı", "Trash emptied"),
                    Some("danger"),
                    None,
                );
            },
        );
    });
    let st_mcan = state.clone();
    dom::on_click_id("move-cancel", move |_| {
        dom::set_hidden("move-modal", true);
        clear_modal_state(&st_mcan, "move-modal");
    });
    let st_mc = state.clone();
    dom::on_click_id("move-confirm", move |_| confirm_move(&st_mc));
    let st_sscan = state.clone();
    dom::on_click_id("share-send-cancel", move |_| {
        dom::set_hidden("share-send-modal", true);
        clear_modal_state(&st_sscan, "share-send-modal");
    });
    let st_sc = state.clone();
    dom::on_click_id("share-send-confirm", move |_| send_share_submit(&st_sc));
    if let Some(sre) = dom::by_id("share-receiver-email") {
        let st_sre = state.clone();
        dom::on_event(sre.as_ref(), "keydown", move |e| {
            if let Ok(ke) = e.dyn_into::<KeyboardEvent>()
                && ke.key() == "Enter"
            {
                ke.prevent_default();
                send_share_submit(&st_sre);
            }
        });
    }
    dom::on_click_id("shares-close", |_| dom::set_hidden("shares-modal", true));
    let st_si = state.clone();
    dom::on_click_id("shares-tab-incoming", move |_| {
        st_si.borrow_mut().shares_tab_incoming = true;
        if let Some(a) = dom::by_id("shares-tab-incoming") {
            let _ = a.class_list().add_1("active");
        }
        if let Some(b) = dom::by_id("shares-tab-sent") {
            let _ = b.class_list().remove_1("active");
        }
        refresh_shares_modal(&st_si);
    });
    let st_ss = state.clone();
    dom::on_click_id("shares-tab-sent", move |_| {
        st_ss.borrow_mut().shares_tab_incoming = false;
        if let Some(a) = dom::by_id("shares-tab-incoming") {
            let _ = a.class_list().remove_1("active");
        }
        if let Some(b) = dom::by_id("shares-tab-sent") {
            let _ = b.class_list().add_1("active");
        }
        refresh_shares_modal(&st_ss);
    });
    let st_ican = state.clone();
    dom::on_click_id("import-cancel", move |_| {
        dom::set_hidden("import-modal", true);
        clear_modal_state(&st_ican, "import-modal");
    });
    let st_ic = state.clone();
    dom::on_click_id("import-confirm", move |_| confirm_import(&st_ic));
    let st_rcan = state.clone();
    dom::on_click_id("restore-cancel", move |_| {
        if st_rcan.borrow().restore_busy {
            return;
        }
        dom::set_hidden("restore-modal", true);
        clear_modal_state(&st_rcan, "restore-modal");
    });
    let st_rc = state.clone();
    dom::on_click_id("restore-confirm", move |_| confirm_restore(&st_rc));
    if let Ok(radios) = dom::document().query_selector_all("input[name=\"restore-mode\"]") {
        for i in 0..radios.length() {
            if let Some(el) = radios.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let st_rm = state.clone();
                let el_c = el.clone();
                dom::on_event(el.as_ref(), "change", move |_| {
                    let replace = el_c
                        .clone()
                        .dyn_into::<HtmlInputElement>()
                        .is_ok_and(|inp| inp.checked() && inp.value() == "replace");
                    let lang = st_rm.borrow().lang;
                    update_restore_mode_ui(lang, replace);
                });
            }
        }
    }
    let st_gc = state.clone();
    dom::on_click_id("guide-close", move |_| {
        close_all_modals(&st_gc);
    });
    let st_gd_done = state.clone();
    dom::on_click_id("guide-done", move |_| {
        close_all_modals(&st_gd_done);
    });
    let st_gd = state.clone();
    dom::on_click_id("guide-download", move |_| {
        let lang = st_gd.borrow().lang;
        spawn_local(async move {
            let res = if native_bridge::is_available() {
                native_bridge::save_guide_pdf(lang.code()).await
            } else {
                let html = guide::build_guide_print_html(lang, "");
                native_bridge::print_html_iframe_with_lang(
                    lang.pick("YazNot-Kullanim-Kilavuzu", "YazNot-User-Guide"),
                    &html,
                    lang.code(),
                )
            };
            if let Ok(v) = res
                && v.get("ok").and_then(|b| b.as_bool()) == Some(true)
                && v.get("printed").and_then(|b| b.as_bool()) != Some(true)
            {
                show_toast(
                    lang.pick("Kılavuz PDF olarak kaydedildi", "Guide saved as PDF"),
                    Some("success"),
                    None,
                );
            }
        });
    });

    // Backdrop click-to-close for all modals
    for id in [
        "modal",
        "section-modal",
        "settings-modal",
        "stats-modal",
        "hidden-modal",
        "trash-modal",
        "move-modal",
        "share-send-modal",
        "shares-modal",
        "import-modal",
        "restore-modal",
        "guide-modal",
    ] {
        if let Some(ov) = dom::by_id(id) {
            let ov_ref = ov.clone();
            let st_bd = state.clone();
            let modal_id = id;
            dom::on_event(ov.as_ref(), "click", move |e| {
                if e.target().as_ref() == Some(ov_ref.as_ref()) {
                    if modal_id == "restore-modal" && st_bd.borrow().restore_busy {
                        return;
                    }
                    if modal_id == "guide-modal" {
                        close_all_modals(&st_bd);
                    } else {
                        dom::set_hidden(modal_id, true);
                        clear_modal_state(&st_bd, modal_id);
                    }
                }
            });
        }
    }
    let _ = update_sync_indicator;
}
