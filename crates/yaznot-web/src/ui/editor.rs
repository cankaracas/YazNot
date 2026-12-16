//! Rich-text contenteditable editor, toolbar (all 16 commands), Canvas image optimizer, paste/drop, word count, focus mode, and auto-save.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    CanvasRenderingContext2d, ClipboardEvent, DragEvent, Element, File, FileReader,
    HtmlCanvasElement, HtmlImageElement, Range,
};

use yaznot_cloud::js_err::now_ms;
use yaznot_cloud::native_bridge;
use yaznot_core::html::{count_words_in_html, html_to_markdown, html_to_plain_text, sanitize_html};
use yaznot_core::i18n;
use yaznot_core::text::escape_html;

use crate::dom;
use crate::state::{ActiveView, ModalPromptKind, ShareTarget, SharedState, persist_sections_async};
use crate::ui::shell::{close_all_dropdown_menus, show_toast};

const MAX_IMAGE_DIM: f64 = 1600.0;
const IMAGE_QUALITY: f64 = 0.85;

type TimerSlot = RefCell<Option<(SharedState, Closure<dyn FnMut()>)>>;

thread_local! {
    static EDITOR_SAVE_CB: TimerSlot = const { RefCell::new(None) };
    static WORD_COUNT_CB: TimerSlot = const { RefCell::new(None) };
    static TOOLBAR_STATE_CB: TimerSlot = const { RefCell::new(None) };
}

pub fn open_item_editor(state: &SharedState, sec_id: &str, grp_id: Option<&str>, item_id: &str) {
    if state.borrow().active_view == ActiveView::Editor {
        flush_editor_save(state);
    }
    let (title, raw_content, lang, focus_mode, is_desktop) = {
        let mut st = state.borrow_mut();
        let Some(it) = st.find_item(sec_id, grp_id, item_id).cloned() else {
            return;
        };
        st.active_section_id = Some(sec_id.to_string());
        st.editing_section_id = Some(sec_id.to_string());
        st.active_group_id = grp_id.map(str::to_string);
        st.active_item_id = Some(item_id.to_string());
        st.active_view = ActiveView::Editor;
        st.editor_dirty = false;
        st.saved_range = None;
        (
            it.title,
            it.content,
            st.lang,
            st.settings.focus_mode,
            st.is_desktop,
        )
    };
    dom::set_hidden("btn-web-share", is_desktop || !dom::supports_web_share());
    let clean_html = sanitize_html(&raw_content);

    crate::ui::views::render_current_view(state);
    dom::set_text("editor-title", &title);
    dom::set_text("editor-save-status", lang.pick("Kaydedildi", "Saved"));
    if let Some(el) = dom::by_id("editor-save-status") {
        el.set_class_name("save-status");
    }
    if let Some(btn) = dom::by_id("btn-focus-mode") {
        let _ = if focus_mode {
            btn.class_list().add_1("active")
        } else {
            btn.class_list().remove_1("active")
        };
        let _ = btn.set_attribute("aria-pressed", if focus_mode { "true" } else { "false" });
    }
    if let Some(ed) = dom::by_id("editor-content") {
        ed.set_inner_html(&clean_html);
        if !dom::is_mobile_viewport()
            && let Ok(he) = ed.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = he.focus();
        }
    }
    update_word_count(state);
    if let Some(mc) = dom::html_by_id("main-content") {
        mc.set_scroll_top(0);
    }
    dom::toggle_body_class("editor-compact", false);
    dom::push_back_sentinel();
}

pub fn close_item_editor(state: &SharedState) {
    flush_editor_save(state);
    {
        let mut st = state.borrow_mut();
        if let Some(id) = st.word_count_timer.take() {
            dom::window().clear_timeout_with_handle(id);
        }
        if let Some(id) = st.toolbar_state_timer.take() {
            dom::window().clear_timeout_with_handle(id);
        }
        st.active_view = if st.active_group_id.is_some() {
            ActiveView::Group
        } else {
            ActiveView::Section
        };
        st.active_item_id = None;
        st.editing_section_id = None;
        st.saved_range = None;
    }
    dom::set_html("editor-content", "");
    dom::toggle_body_class("editor-compact", false);
    crate::ui::views::render_current_view(state);
    crate::shortcuts::trigger_v8_gc();
}

pub fn snapshot_editor(state: &SharedState) -> bool {
    let dirty = state.borrow().editor_dirty;
    if !dirty {
        return false;
    }
    let raw_html = dom::by_id("editor-content")
        .map(|e| e.inner_html())
        .unwrap_or_default();
    let clean = sanitize_html(&raw_html);
    let now = now_ms() as u64;
    let mut st = state.borrow_mut();
    let sec_id = st
        .editing_section_id
        .clone()
        .or_else(|| st.active_section_id.clone());
    let grp_id = st.active_group_id.clone();
    let item_id = st.active_item_id.clone();
    if let (Some(sid), Some(iid)) = (sec_id, item_id)
        && let Some(it) = st.find_item_mut(&sid, grp_id.as_deref(), &iid)
    {
        it.content = clean;
        it.updated_at = yaznot_core::models::bump_timestamp(it.updated_at.max(it.created_at), now);
        st.editor_dirty = false;
        return true;
    }
    st.editor_dirty = false;
    false
}

/// Clear any pending debounce timer and snapshot dirty editor content into state without starting
/// a separate cloud persist (used when another mutation such as title rename persists right after).
pub fn flush_editor_snapshot_only(state: &SharedState) -> bool {
    let timer = state.borrow_mut().editor_save_timer.take();
    if let Some(id) = timer {
        dom::window().clear_timeout_with_handle(id);
    }
    snapshot_editor(state)
}

/// Pure guard deciding whether an incoming cloud update may replace the open editor DOM.
pub fn can_refresh_open_editor(
    editor_dirty: bool,
    has_save_timer: bool,
    local_updated_at: u64,
    incoming_updated_at: u64,
) -> bool {
    !editor_dirty && !has_save_timer && incoming_updated_at > local_updated_at
}

fn is_editor_content_focused() -> bool {
    let Some(ed) = dom::by_id("editor-content") else {
        return false;
    };
    dom::document()
        .active_element()
        .is_some_and(|active| active == ed || ed.contains(Some(&active)))
}

pub fn refresh_open_editor_from_state(state: &SharedState) {
    let maybe_item = {
        let st = state.borrow();
        if st.active_view != ActiveView::Editor
            || st.editor_dirty
            || st.editor_save_timer.is_some()
            || matches!(st.prompt_kind, Some(ModalPromptKind::RenameEditorTitle))
        {
            return;
        }
        let Some(sec_id) = st
            .editing_section_id
            .as_deref()
            .or(st.active_section_id.as_deref())
        else {
            return;
        };
        let Some(item_id) = st.active_item_id.as_deref() else {
            return;
        };
        st.find_item(sec_id, st.active_group_id.as_deref(), item_id)
            .cloned()
    };
    let Some(it) = maybe_item else {
        return;
    };
    let clean_html = sanitize_html(&it.content);
    if let Some(title_el) = dom::by_id("editor-title")
        && title_el.text_content().as_deref() != Some(it.title.as_str())
    {
        title_el.set_text_content(Some(&it.title));
    }
    if let Some(ed) = dom::by_id("editor-content") {
        let cur_clean = sanitize_html(&ed.inner_html());
        if cur_clean != clean_html {
            let was_focused = is_editor_content_focused();
            ed.set_inner_html(&clean_html);
            if was_focused {
                place_caret_at_end();
            }
        }
    }
    update_word_count(state);
}

pub fn flush_editor_save(state: &SharedState) {
    let timer = state.borrow_mut().editor_save_timer.take();
    if let Some(id) = timer {
        dom::window().clear_timeout_with_handle(id);
    }
    if snapshot_editor(state) {
        persist_sections_async(state);
    } else {
        let lang = state.borrow().lang;
        dom::set_text("editor-save-status", lang.pick("Kaydedildi", "Saved"));
        if let Some(el) = dom::by_id("editor-save-status") {
            el.set_class_name("save-status");
        }
    }
}

fn schedule_editor_save(state: &SharedState) {
    let (was_dirty, lang, prev_timer) = {
        let mut st = state.borrow_mut();
        let was_dirty = st.editor_dirty;
        st.editor_dirty = true;
        (was_dirty, st.lang, st.editor_save_timer.take())
    };
    if let Some(id) = prev_timer {
        dom::window().clear_timeout_with_handle(id);
    }
    if !was_dirty {
        dom::set_text(
            "editor-save-status",
            lang.pick("Kaydediliyor...", "Saving..."),
        );
        if let Some(el) = dom::by_id("editor-save-status") {
            el.set_class_name("save-status saving");
        }
    }
    let timer_id = EDITOR_SAVE_CB.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            let st_c = state.clone();
            let cb = Closure::<dyn FnMut()>::new(move || {
                st_c.borrow_mut().editor_save_timer = None;
                if snapshot_editor(&st_c) {
                    persist_sections_async(&st_c);
                } else {
                    let l = st_c.borrow().lang;
                    dom::set_text("editor-save-status", l.pick("Kaydedildi", "Saved"));
                    if let Some(el) = dom::by_id("editor-save-status") {
                        el.set_class_name("save-status");
                    }
                }
            });
            *guard = Some((state.clone(), cb));
        }
        guard.as_ref().and_then(|(_, cb)| {
            dom::window()
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.as_ref().unchecked_ref(),
                    700,
                )
                .ok()
        })
    });
    if let Some(id) = timer_id {
        state.borrow_mut().editor_save_timer = Some(id);
    }
}

pub fn refresh_open_editor_lang(state: &SharedState) {
    let (is_editor, dirty, lang) = {
        let st = state.borrow();
        (
            st.active_view == ActiveView::Editor,
            st.editor_dirty,
            st.lang,
        )
    };
    if !is_editor {
        return;
    }
    update_word_count(state);
    dom::set_text(
        "editor-save-status",
        if dirty {
            lang.pick("Kaydediliyor...", "Saving...")
        } else {
            lang.pick("Kaydedildi", "Saved")
        },
    );
}

fn update_word_count(state: &SharedState) {
    let html = dom::by_id("editor-content")
        .map(|e| e.inner_html())
        .unwrap_or_default();
    let words = count_words_in_html(&html);
    let mins = (words / 200).max(1);
    let lang = state.borrow().lang;
    dom::set_text("editor-word-count", &i18n::fmt_words(lang, words));
    dom::set_text("editor-read-time", &i18n::fmt_read_min(lang, mins));
}

fn schedule_word_count(state: &SharedState) {
    if let Some(id) = state.borrow_mut().word_count_timer.take() {
        dom::window().clear_timeout_with_handle(id);
    }
    let timer_id = WORD_COUNT_CB.with(|cell| {
        let mut guard = cell.borrow_mut();
        if guard.is_none() {
            let st_c = state.clone();
            let cb = Closure::<dyn FnMut()>::new(move || {
                st_c.borrow_mut().word_count_timer = None;
                update_word_count(&st_c);
            });
            *guard = Some((state.clone(), cb));
        }
        guard.as_ref().and_then(|(_, cb)| {
            dom::window()
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.as_ref().unchecked_ref(),
                    180,
                )
                .ok()
        })
    });
    if let Some(id) = timer_id {
        state.borrow_mut().word_count_timer = Some(id);
    }
}

fn save_selection(state: &SharedState) {
    let Some(ed) = dom::by_id("editor-content") else {
        return;
    };
    if let Ok(Some(sel)) = dom::window().get_selection()
        && sel.range_count() > 0
        && let Ok(range) = sel.get_range_at(0)
        && let Ok(anc) = range.common_ancestor_container()
        && ed.contains(Some(&anc))
        && let Ok(cloned) = range.clone_range().dyn_into::<Range>()
    {
        state.borrow_mut().saved_range = Some(cloned);
    }
}

pub fn restore_selection(state: &SharedState) {
    let saved = state.borrow().saved_range.clone();
    if let Some(r) = saved
        && let Ok(Some(sel)) = dom::window().get_selection()
    {
        let _ = sel.remove_all_ranges();
        let _ = sel.add_range(&r);
    }
}

pub fn place_caret_at_end() {
    let Some(ed) = dom::by_id("editor-content") else {
        return;
    };
    if let Ok(range) = dom::document().create_range()
        && let Ok(Some(sel)) = dom::window().get_selection()
    {
        let _ = range.select_node_contents(&ed);
        range.collapse_with_to_start(false);
        let _ = sel.remove_all_ranges();
        let _ = sel.add_range(&range);
    }
}

#[allow(deprecated)]
fn exec_cmd(cmd: &str, val: Option<&str>) {
    if let Ok(doc) = dom::document().dyn_into::<web_sys::HtmlDocument>() {
        let _ = match val {
            Some(v) => doc.exec_command_with_show_ui_and_value(cmd, false, v),
            None => doc.exec_command(cmd),
        };
    }
}

#[allow(deprecated)]
fn query_cmd_state(cmd: &str) -> bool {
    dom::document()
        .dyn_into::<web_sys::HtmlDocument>()
        .ok()
        .and_then(|d| d.query_command_state(cmd).ok())
        .unwrap_or(false)
}

fn current_block_tag() -> String {
    let Ok(Some(sel)) = dom::window().get_selection() else {
        return String::new();
    };
    let Some(anchor) = sel.anchor_node() else {
        return String::new();
    };
    let el = if anchor.node_type() == web_sys::Node::ELEMENT_NODE {
        anchor.dyn_into::<Element>().ok()
    } else {
        anchor.parent_element()
    };
    el.and_then(|e| e.closest("h1,h2,h3,blockquote,pre,p,div").ok().flatten())
        .map(|b| b.tag_name().to_lowercase())
        .unwrap_or_default()
}

fn update_toolbar_state() {
    let block = current_block_tag();
    let cmds = [
        ("bold", query_cmd_state("bold")),
        ("italic", query_cmd_state("italic")),
        ("underline", query_cmd_state("underline")),
        ("strike", query_cmd_state("strikeThrough")),
        ("ul", query_cmd_state("insertUnorderedList")),
        ("ol", query_cmd_state("insertOrderedList")),
        ("h1", block == "h1"),
        ("h2", block == "h2"),
        ("h3", block == "h3"),
        ("quote", block == "blockquote"),
    ];
    for (name, active) in cmds {
        if let Ok(Some(btn)) = dom::document().query_selector(&format!(
            "#editor-toolbar .toolbar-btn[data-cmd=\"{name}\"]"
        )) {
            let _ = if active {
                btn.class_list().add_1("active")
            } else {
                btn.class_list().remove_1("active")
            };
        }
    }
}

pub fn insert_html_at_caret(state: &SharedState, html: &str) {
    if let Some(ed) = dom::html_by_id("editor-content") {
        let _ = ed.focus();
    }
    restore_selection(state);
    exec_cmd("insertHTML", Some(html));
    schedule_editor_save(state);
    schedule_word_count(state);
}

pub fn insert_speech_text(state: &SharedState, text: &str) {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut collapsed = norm.clone();
    while collapsed.contains("\n\n\n") {
        collapsed = collapsed.replace("\n\n\n", "\n\n");
    }
    let html = escape_html(collapsed.trim()).replace('\n', "<br>");
    if html.is_empty() {
        return;
    }
    if state.borrow().saved_range.is_none() {
        place_caret_at_end();
    }
    insert_html_at_caret(state, &html);
    let lang = state.borrow().lang;
    show_toast(
        lang.pick("Metin nota eklendi", "Text added to note"),
        Some("success"),
        None,
    );
}

fn handle_toolbar_cmd(state: &SharedState, cmd: &str) {
    if cmd == "stt" {
        save_selection(state);
        crate::ui::stt::open_stt_modal(state);
        return;
    }
    if cmd == "link" {
        save_selection(state);
        let selected_text = dom::window()
            .get_selection()
            .ok()
            .flatten()
            .filter(|s| !s.is_collapsed())
            .and_then(|s| s.to_string().as_string())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        state.borrow_mut().pending_link_text = selected_text;
        crate::ui::modals::open_prompt(state, ModalPromptKind::InsertLink);
        return;
    }
    if cmd == "image" {
        save_selection(state);
        pick_and_insert_image(state);
        return;
    }

    save_selection(state);
    if let Some(ed) = dom::html_by_id("editor-content") {
        let _ = ed.focus();
    }
    restore_selection(state);

    match cmd {
        "undo" => exec_cmd("undo", None),
        "redo" => exec_cmd("redo", None),
        "bold" => exec_cmd("bold", None),
        "italic" => exec_cmd("italic", None),
        "underline" => exec_cmd("underline", None),
        "strike" => exec_cmd("strikeThrough", None),
        "ul" => exec_cmd("insertUnorderedList", None),
        "ol" => exec_cmd("insertOrderedList", None),
        "mark" => {
            if let Ok(Some(sel)) = dom::window().get_selection()
                && sel.range_count() > 0
            {
                // Toggle OFF if selection/caret is already inside a <mark> element
                let existing_mark = sel.anchor_node().and_then(|anchor| {
                    let el = if anchor.node_type() == web_sys::Node::ELEMENT_NODE {
                        anchor.dyn_into::<Element>().ok()
                    } else {
                        anchor.parent_element()
                    };
                    el.and_then(|e| e.closest("mark").ok().flatten())
                });
                if let Some(mark_el) = existing_mark {
                    if let Some(parent) = mark_el.parent_node() {
                        while let Some(child) = mark_el.first_child() {
                            let _ = parent.insert_before(&child, Some(&mark_el));
                        }
                        let _ = parent.remove_child(&mark_el);
                    }
                } else if !sel.is_collapsed()
                    && let Ok(range) = sel.get_range_at(0)
                    && let Ok(frag) = range.clone_contents()
                {
                    let tmp = dom::create_el("div", "");
                    let _ = tmp.append_child(&frag);
                    let inner = sanitize_html(&tmp.inner_html());
                    if !inner.is_empty() {
                        exec_cmd("insertHTML", Some(&format!("<mark>{inner}</mark>")));
                    }
                }
            }
        }
        "h1" | "h2" | "h3" | "quote" => {
            let tag = if cmd == "quote" { "blockquote" } else { cmd };
            let cur = current_block_tag();
            if cur == tag {
                exec_cmd("formatBlock", Some("p"));
            } else {
                exec_cmd("formatBlock", Some(tag));
            }
        }
        "clear" => {
            exec_cmd("removeFormat", None);
            exec_cmd("formatBlock", Some("p"));
        }
        _ => {}
    }
    save_selection(state);
    update_toolbar_state();
    schedule_editor_save(state);
    schedule_word_count(state);
}

thread_local! {
    static NEXT_IMG_JOB_ID: Cell<u32> = const { Cell::new(1) };
    static IMG_JOBS: RefCell<HashMap<u32, Closure<dyn FnMut()>>> = RefCell::new(HashMap::new());
}

fn alloc_img_job_id() -> u32 {
    NEXT_IMG_JOB_ID.with(|c| {
        let id = c.get();
        c.set(id.wrapping_add(1).max(1));
        id
    })
}

fn release_img_job_deferred(id: u32) {
    spawn_local(async move {
        IMG_JOBS.with(|m| {
            m.borrow_mut().remove(&id);
        });
    });
}

fn pick_and_insert_image(state: &SharedState) {
    if native_bridge::is_available() {
        let st_c = state.clone();
        spawn_local(async move {
            if let Ok(val) = native_bridge::pick_image().await
                && val.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && let Some(data_url) = val.get("dataUrl").and_then(|v| v.as_str())
            {
                optimize_and_insert_data_url(&st_c, data_url.to_string());
            }
        });
        return;
    }
    let input = dom::create_el("input", "hidden");
    let Ok(inp) = input.clone().dyn_into::<web_sys::HtmlInputElement>() else {
        return;
    };
    inp.set_type("file");
    inp.set_accept("image/*");
    let _ = dom::body().append_child(&input);
    let job_id = alloc_img_job_id();
    let cancel_job_id = alloc_img_job_id();
    let st_c = state.clone();
    let inp_c = inp.clone();
    let el_rm = input.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        inp_c.set_onchange(None);
        el_rm.remove();
        if let Some(files) = inp_c.files()
            && let Some(file) = files.get(0)
        {
            process_image_file(&st_c, file);
        }
        release_img_job_deferred(job_id);
        release_img_job_deferred(cancel_job_id);
    });
    let inp_can = inp.clone();
    let el_rm_can = input.clone();
    let cancel_cb = Closure::<dyn FnMut()>::new(move || {
        inp_can.set_onchange(None);
        el_rm_can.remove();
        release_img_job_deferred(job_id);
        release_img_job_deferred(cancel_job_id);
    });
    inp.set_onchange(Some(cb.as_ref().unchecked_ref()));
    let _ = inp.add_event_listener_with_callback("cancel", cancel_cb.as_ref().unchecked_ref());
    IMG_JOBS.with(|m| {
        let mut map = m.borrow_mut();
        map.insert(job_id, cb);
        map.insert(cancel_job_id, cancel_cb);
    });
    inp.click();
}

fn process_image_file(state: &SharedState, file: File) {
    let reader = match FileReader::new() {
        Ok(r) => r,
        Err(_) => return,
    };
    let load_id = alloc_img_job_id();
    let err_id = alloc_img_job_id();
    let r_load = reader.clone();
    let st_c = state.clone();
    let on_load = Closure::<dyn FnMut()>::new(move || {
        r_load.set_onload(None);
        r_load.set_onerror(None);
        if let Ok(res) = r_load.result()
            && let Some(data_url) = res.as_string()
        {
            optimize_and_insert_data_url(&st_c, data_url);
        }
        release_img_job_deferred(load_id);
        release_img_job_deferred(err_id);
    });
    let r_err = reader.clone();
    let on_err = Closure::<dyn FnMut()>::new(move || {
        r_err.set_onload(None);
        r_err.set_onerror(None);
        release_img_job_deferred(load_id);
        release_img_job_deferred(err_id);
    });
    reader.set_onload(Some(on_load.as_ref().unchecked_ref()));
    reader.set_onerror(Some(on_err.as_ref().unchecked_ref()));
    IMG_JOBS.with(|m| {
        let mut map = m.borrow_mut();
        map.insert(load_id, on_load);
        map.insert(err_id, on_err);
    });
    let _ = reader.read_as_data_url(&file);
}

fn optimize_and_insert_data_url(state: &SharedState, data_url: String) {
    // Reject SVG data URLs to match sanitizer policy and prevent script payloads
    if data_url.starts_with("data:image/svg+xml") {
        let lang = state.borrow().lang;
        show_toast(
            lang.pick(
                "SVG görselleri güvenlik nedeniyle desteklenmiyor.",
                "SVG images are not supported for security reasons.",
            ),
            Some("warning"),
            None,
        );
        return;
    }
    if data_url.starts_with("data:image/gif") {
        insert_html_at_caret(
            state,
            &format!(r#"<img src="{}" alt="">"#, escape_html(&data_url)),
        );
        return;
    }
    let Ok(img) = HtmlImageElement::new() else {
        insert_html_at_caret(
            state,
            &format!(r#"<img src="{}" alt="">"#, escape_html(&data_url)),
        );
        return;
    };
    let load_id = alloc_img_job_id();
    let err_id = alloc_img_job_id();
    let img_c = img.clone();
    let st_c = state.clone();
    let orig = data_url.clone();
    let cb = Closure::<dyn FnMut()>::new(move || {
        img_c.set_onload(None);
        img_c.set_onerror(None);
        let w = img_c.natural_width() as f64;
        let h = img_c.natural_height() as f64;
        if w <= 0.0 || h <= 0.0 {
            insert_html_at_caret(
                &st_c,
                &format!(r#"<img src="{}" alt="">"#, escape_html(&orig)),
            );
            release_img_job_deferred(load_id);
            release_img_job_deferred(err_id);
            return;
        }
        let scale = (MAX_IMAGE_DIM / w.max(h)).min(1.0);
        if scale >= 1.0 && orig.len() < 500_000 {
            insert_html_at_caret(
                &st_c,
                &format!(r#"<img src="{}" alt="">"#, escape_html(&orig)),
            );
            release_img_job_deferred(load_id);
            release_img_job_deferred(err_id);
            return;
        }
        let tw = (w * scale).round().max(1.0) as u32;
        let th = (h * scale).round().max(1.0) as u32;
        if let Ok(el) = dom::document().create_element("canvas")
            && let Ok(canvas) = el.dyn_into::<HtmlCanvasElement>()
        {
            canvas.set_width(tw);
            canvas.set_height(th);
            if let Ok(Some(ctx_obj)) = canvas.get_context("2d")
                && let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>()
            {
                ctx.set_image_smoothing_enabled(true);
                let _ = ctx.draw_image_with_html_image_element_and_dw_and_dh(
                    &img_c, 0.0, 0.0, tw as f64, th as f64,
                );
                let out = canvas
                    .to_data_url_with_type_and_encoder_options(
                        "image/webp",
                        &wasm_bindgen::JsValue::from_f64(IMAGE_QUALITY),
                    )
                    .ok()
                    .filter(|s| s.starts_with("data:image/webp"))
                    .or_else(|| {
                        canvas
                            .to_data_url_with_type_and_encoder_options(
                                "image/jpeg",
                                &wasm_bindgen::JsValue::from_f64(IMAGE_QUALITY),
                            )
                            .ok()
                    });
                let chosen = match out {
                    Some(ref o) if o.len() < orig.len() => o.as_str(),
                    _ => orig.as_str(),
                };
                insert_html_at_caret(
                    &st_c,
                    &format!(r#"<img src="{}" alt="">"#, escape_html(chosen)),
                );
                release_img_job_deferred(load_id);
                release_img_job_deferred(err_id);
                return;
            }
        }
        insert_html_at_caret(
            &st_c,
            &format!(r#"<img src="{}" alt="">"#, escape_html(&orig)),
        );
        release_img_job_deferred(load_id);
        release_img_job_deferred(err_id);
    });
    let img_err = img.clone();
    let st_err = state.clone();
    let orig_err = data_url.clone();
    let on_err = Closure::<dyn FnMut()>::new(move || {
        img_err.set_onload(None);
        img_err.set_onerror(None);
        insert_html_at_caret(
            &st_err,
            &format!(r#"<img src="{}" alt="">"#, escape_html(&orig_err)),
        );
        release_img_job_deferred(load_id);
        release_img_job_deferred(err_id);
    });
    img.set_onload(Some(cb.as_ref().unchecked_ref()));
    img.set_onerror(Some(on_err.as_ref().unchecked_ref()));
    IMG_JOBS.with(|m| {
        let mut map = m.borrow_mut();
        map.insert(load_id, cb);
        map.insert(err_id, on_err);
    });
    img.set_src(&data_url);
}

pub fn toggle_focus_mode(state: &SharedState) {
    let next = {
        let mut st = state.borrow_mut();
        st.settings.focus_mode = !st.settings.focus_mode;
        st.persist_settings();
        st.settings.focus_mode
    };
    dom::toggle_body_class("focus-mode", next);
    if let Some(btn) = dom::by_id("btn-focus-mode") {
        let _ = if next {
            btn.class_list().add_1("active")
        } else {
            btn.class_list().remove_1("active")
        };
        let _ = btn.set_attribute("aria-pressed", if next { "true" } else { "false" });
    }
}

pub fn setup_editor_events(state: &SharedState) {
    let st_back = state.clone();
    dom::on_click_id("btn-back-from-editor", move |_| close_item_editor(&st_back));
    let st_title = state.clone();
    dom::on_click_id("editor-title", move |_| {
        crate::ui::modals::open_prompt(&st_title, ModalPromptKind::RenameEditorTitle);
    });
    let st_stt = state.clone();
    dom::on_click_id("btn-stt", move |_| {
        save_selection(&st_stt);
        crate::ui::stt::open_stt_modal(&st_stt);
    });
    let st_fm = state.clone();
    dom::on_click_id("btn-focus-mode", move |_| toggle_focus_mode(&st_fm));
    let st_fe = state.clone();
    dom::on_click_id("btn-focus-exit", move |_| toggle_focus_mode(&st_fe));

    // Editor export / share
    let st_sh = state.clone();
    dom::on_click_id("btn-share-item", move |_| {
        close_all_dropdown_menus();
        flush_editor_save(&st_sh);
        let (sid, gid, iid) = {
            let st = st_sh.borrow();
            (
                st.editing_section_id
                    .clone()
                    .or_else(|| st.active_section_id.clone()),
                st.active_group_id.clone(),
                st.active_item_id.clone(),
            )
        };
        if let (Some(section_id), Some(item_id)) = (sid, iid) {
            crate::ui::modals::open_share_send(
                &st_sh,
                ShareTarget::Item {
                    section_id,
                    group_id: gid,
                    item_id,
                },
            );
        }
    });
    let st_wsh = state.clone();
    dom::on_click_id("btn-web-share", move |_| {
        close_all_dropdown_menus();
        flush_editor_save(&st_wsh);
        let (title, html) = current_editor_title_and_html(&st_wsh);
        let plain = html_to_plain_text(&html);
        let lang = st_wsh.borrow().lang;
        spawn_local(async move {
            let nav = dom::window().navigator();
            let share_data = js_sys::Object::new();
            let _ = js_sys::Reflect::set(
                &share_data,
                &wasm_bindgen::JsValue::from_str("title"),
                &wasm_bindgen::JsValue::from_str(&title),
            );
            let share_text = if plain.trim().is_empty() {
                title.clone()
            } else {
                format!("{title}\n\n{plain}")
            };
            let _ = js_sys::Reflect::set(
                &share_data,
                &wasm_bindgen::JsValue::from_str("text"),
                &wasm_bindgen::JsValue::from_str(&share_text),
            );
            let shared = if let Ok(share_fn_v) =
                js_sys::Reflect::get(nav.as_ref(), &wasm_bindgen::JsValue::from_str("share"))
                && let Ok(share_fn) = share_fn_v.dyn_into::<js_sys::Function>()
                && let Ok(p_val) = share_fn.call1(nav.as_ref(), &share_data)
                && let Ok(p) = p_val.dyn_into::<js_sys::Promise>()
            {
                match wasm_bindgen_futures::JsFuture::from(p).await {
                    Ok(_) => true,
                    Err(err) => {
                        let name =
                            js_sys::Reflect::get(&err, &wasm_bindgen::JsValue::from_str("name"))
                                .ok()
                                .and_then(|v| v.as_string())
                                .unwrap_or_default();
                        if name == "AbortError" {
                            return;
                        }
                        false
                    }
                }
            } else {
                false
            };
            if !shared {
                let cp = nav.clipboard().write_text(&share_text);
                match wasm_bindgen_futures::JsFuture::from(cp).await {
                    Ok(_) => show_toast(
                        lang.pick("Not metni panoya kopyalandı", "Note copied to clipboard"),
                        Some("success"),
                        None,
                    ),
                    Err(_) => show_toast(
                        lang.pick("Paylaşım başlatılamadı", "Could not share note"),
                        Some("warning"),
                        None,
                    ),
                }
            }
        });
    });

    let st_pdf = state.clone();
    dom::on_click_id("btn-export-pdf", move |_| {
        close_all_dropdown_menus();
        flush_editor_save(&st_pdf);
        let (title, html) = current_editor_title_and_html(&st_pdf);
        let lang = st_pdf.borrow().lang;
        spawn_local(async move {
            let res = if native_bridge::is_available() {
                native_bridge::export_pdf(&title, &html).await
            } else {
                native_bridge::print_html_iframe_with_lang(&title, &html, lang.code())
            };
            match res {
                Ok(v)
                    if v.get("ok").and_then(|b| b.as_bool()) == Some(true)
                        && v.get("printed").and_then(|b| b.as_bool()) != Some(true) =>
                {
                    show_toast(
                        lang.pick("PDF olarak dışa aktarıldı", "Exported as PDF"),
                        Some("success"),
                        None,
                    );
                }
                Ok(v)
                    if v.get("canceled").and_then(|b| b.as_bool()) != Some(true)
                        && v.get("error").is_some() =>
                {
                    show_toast(
                        lang.pick("PDF dışa aktarılamadı", "PDF export failed"),
                        Some("danger"),
                        None,
                    );
                }
                Err(_) => show_toast(
                    lang.pick("PDF dışa aktarılamadı", "PDF export failed"),
                    Some("danger"),
                    None,
                ),
                _ => {}
            }
        });
    });
    let st_txt = state.clone();
    dom::on_click_id("btn-export-txt", move |_| {
        close_all_dropdown_menus();
        flush_editor_save(&st_txt);
        let (title, html) = current_editor_title_and_html(&st_txt);
        let txt = html_to_plain_text(&html);
        let lang = st_txt.borrow().lang;
        spawn_local(async move {
            let res = if native_bridge::is_available() {
                native_bridge::save_text_file(&title, &txt, "txt").await
            } else {
                let fname = format!(
                    "{}.txt",
                    yaznot_core::text::sanitize_file_name_with_fallback(
                        &title,
                        lang.pick("belge", "document")
                    )
                );
                native_bridge::download_blob_text(&txt, &fname, "text/plain;charset=utf-8")
            };
            if let Ok(v) = res
                && v.get("ok").and_then(|b| b.as_bool()) == Some(true)
            {
                show_toast(
                    lang.pick("TXT olarak dışa aktarıldı", "Exported as TXT"),
                    Some("success"),
                    None,
                );
            }
        });
    });
    let st_md = state.clone();
    dom::on_click_id("btn-export-md", move |_| {
        close_all_dropdown_menus();
        flush_editor_save(&st_md);
        let (title, html) = current_editor_title_and_html(&st_md);
        let md = format!("# {title}\n\n{}", html_to_markdown(&html));
        let lang = st_md.borrow().lang;
        spawn_local(async move {
            let res = if native_bridge::is_available() {
                native_bridge::save_text_file(&title, &md, "md").await
            } else {
                let fname = format!(
                    "{}.md",
                    yaznot_core::text::sanitize_file_name_with_fallback(
                        &title,
                        lang.pick("belge", "document")
                    )
                );
                native_bridge::download_blob_text(&md, &fname, "text/markdown;charset=utf-8")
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
    });

    // Toolbar buttons (delegated pointerdown preventDefault preserves caret on mouse & Android touch)
    if let Some(toolbar) = dom::by_id("editor-toolbar") {
        let st_pd = state.clone();
        dom::on_event(toolbar.as_ref(), "pointerdown", move |e| {
            if dom::event_closest(&e, ".toolbar-btn[data-cmd]").is_some() {
                e.prevent_default();
                save_selection(&st_pd);
            }
        });
        let st_click = state.clone();
        dom::on_event(toolbar.as_ref(), "click", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".toolbar-btn[data-cmd]")
                && let Some(cmd) = btn.get_attribute("data-cmd")
            {
                handle_toolbar_cmd(&st_click, &cmd);
            }
        });
    }

    // Contenteditable events
    if let Some(ed) = dom::by_id("editor-content") {
        let st_in = state.clone();
        dom::on_event(ed.as_ref(), "input", move |_| {
            schedule_editor_save(&st_in);
            schedule_word_count(&st_in);
        });

        let st_paste = state.clone();
        dom::on_event(ed.as_ref(), "paste", move |e| {
            let Ok(ce) = e.dyn_into::<ClipboardEvent>() else {
                return;
            };
            let Some(dt) = ce.clipboard_data() else {
                return;
            };
            let items = dt.items();
            for i in 0..items.length() {
                if let Some(item) = items.get(i)
                    && item.type_().starts_with("image/")
                    && let Ok(Some(file)) = item.get_as_file()
                {
                    ce.prevent_default();
                    save_selection(&st_paste);
                    process_image_file(&st_paste, file);
                    return;
                }
            }
            if let Ok(html) = dt.get_data("text/html")
                && !html.is_empty()
            {
                ce.prevent_default();
                let clean = sanitize_html(&html);
                if !clean.is_empty() {
                    exec_cmd("insertHTML", Some(&clean));
                } else if let Ok(plain) = dt.get_data("text/plain") {
                    exec_cmd("insertText", Some(&plain));
                }
                schedule_editor_save(&st_paste);
                schedule_word_count(&st_paste);
            }
        });

        dom::on_event(ed.as_ref(), "dragover", |e| {
            e.prevent_default();
            if let Ok(de) = e.dyn_into::<DragEvent>()
                && let Some(dt) = de.data_transfer()
            {
                dt.set_drop_effect("copy");
            }
        });
        let st_drop = state.clone();
        dom::on_event(ed.as_ref(), "drop", move |e| {
            let Ok(de) = e.dyn_into::<DragEvent>() else {
                return;
            };
            let Some(dt) = de.data_transfer() else {
                return;
            };
            if let Some(files) = dt.files()
                && files.length() > 0
            {
                de.prevent_default();
                save_selection(&st_drop);
                for i in 0..files.length() {
                    if let Some(f) = files.get(i)
                        && f.type_().starts_with("image/")
                    {
                        process_image_file(&st_drop, f);
                    }
                }
            }
        });

        dom::on_event(ed.as_ref(), "click", |e| {
            if let Some(t) = e.target().and_then(|t| t.dyn_into::<Element>().ok())
                && let Ok(Some(anchor)) = t.closest("a[href]")
                && let Some(href) = anchor.get_attribute("href")
            {
                e.prevent_default();
                spawn_local(async move {
                    if native_bridge::is_available() {
                        let _ = native_bridge::open_external(&href).await;
                    } else {
                        let _ = native_bridge::open_external_url(&href);
                    }
                });
            }
        });
    }

    // Selection change debounced 120ms
    let st_sel = state.clone();
    dom::on_event(dom::document().as_ref(), "selectionchange", move |_| {
        if st_sel.borrow().active_view != ActiveView::Editor {
            return;
        }
        save_selection(&st_sel);
        if let Some(id) = st_sel.borrow_mut().toolbar_state_timer.take() {
            dom::window().clear_timeout_with_handle(id);
        }
        let timer_id = TOOLBAR_STATE_CB.with(|cell| {
            let mut guard = cell.borrow_mut();
            if guard.is_none() {
                let st_t = st_sel.clone();
                let cb = Closure::<dyn FnMut()>::new(move || {
                    st_t.borrow_mut().toolbar_state_timer = None;
                    update_toolbar_state();
                });
                *guard = Some((st_sel.clone(), cb));
            }
            guard.as_ref().and_then(|(_, cb)| {
                dom::window()
                    .set_timeout_with_callback_and_timeout_and_arguments_0(
                        cb.as_ref().unchecked_ref(),
                        120,
                    )
                    .ok()
            })
        });
        if let Some(id) = timer_id {
            st_sel.borrow_mut().toolbar_state_timer = Some(id);
        }
    });

    // Scroll compact header on mobile with hysteresis (>56 on, <24 off) to prevent layout flicker
    let st_sc = state.clone();
    if let Some(mc) = dom::by_id("main-content") {
        let mc_ref = mc.clone();
        dom::on_event(mc.as_ref(), "scroll", move |_| {
            if st_sc.borrow().active_view == ActiveView::Editor {
                // Keep sticky header stable while soft keyboard is open to avoid mid-keystroke scroll jumps
                if dom::body().class_list().contains("kb-open") {
                    return;
                }
                let top = mc_ref.scroll_top();
                let is_compact = dom::body().class_list().contains("editor-compact");
                if !is_compact && top > 56 {
                    dom::toggle_body_class("editor-compact", true);
                } else if is_compact && top < 24 {
                    dom::toggle_body_class("editor-compact", false);
                }
            }
        });
    }
}

fn current_editor_title_and_html(state: &SharedState) -> (String, String) {
    let st = state.borrow();
    let title = st
        .editing_section_id
        .as_deref()
        .or(st.active_section_id.as_deref())
        .zip(st.active_item_id.as_deref())
        .and_then(|(sid, iid)| st.find_item(sid, st.active_group_id.as_deref(), iid))
        .map(|i| i.title.clone())
        .unwrap_or_else(|| st.lang.pick("Belge", "Document").to_string());
    let html = dom::by_id("editor-content")
        .map(|e| sanitize_html(&e.inner_html()))
        .unwrap_or_default();
    (title, html)
}

#[cfg(test)]
mod tests {
    use super::can_refresh_open_editor;

    #[test]
    fn never_refreshes_open_editor_while_dirty_or_saving_or_not_newer() {
        assert!(!can_refresh_open_editor(true, false, 100, 200));
        assert!(!can_refresh_open_editor(false, true, 100, 200));
        assert!(!can_refresh_open_editor(false, false, 200, 200));
        assert!(!can_refresh_open_editor(false, false, 300, 200));
        assert!(can_refresh_open_editor(false, false, 100, 200));
    }
}
