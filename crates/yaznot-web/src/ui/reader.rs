//! Book Reader mode with scroll progress %, 2px top progress bar, and auto-hiding topbar.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::Element;

use yaznot_cloud::native_bridge;
use yaznot_core::html::sanitize_html;
use yaznot_core::models::{Item, SectionStructure, ViewType};
use yaznot_core::text::escape_html_simple;

use crate::dom;
use crate::state::SharedState;

pub fn open_reader_section(state: &SharedState) {
    let (title, chapters, is_grid, lang) = {
        let st = state.borrow();
        let Some(sid) = st.active_section_id.as_deref() else {
            return;
        };
        let Some(sec) = st.find_section(sid) else {
            return;
        };
        let mut items: Vec<Item> = Vec::new();
        if sec.structure == SectionStructure::Grouped {
            if let Some(gs) = sec.groups.as_ref() {
                for g in gs {
                    items.extend(g.items.clone());
                }
            }
        } else if let Some(its) = sec.items.as_ref() {
            items.extend(its.clone());
        }
        (
            format!("{} {}", sec.icon, sec.name),
            items,
            sec.view_type == ViewType::Grid,
            st.lang,
        )
    };
    open_reader_with_items(state, &title, &chapters, is_grid, lang);
}

pub fn open_reader_group(state: &SharedState) {
    let (title, chapters, is_grid, lang) = {
        let st = state.borrow();
        let Some(sid) = st.active_section_id.as_deref() else {
            return;
        };
        let Some(gid) = st.active_group_id.as_deref() else {
            return;
        };
        let Some(sec) = st.find_section(sid) else {
            return;
        };
        let Some(grp) = st.find_group(sid, gid) else {
            return;
        };
        (
            format!("{} — {}", sec.name, grp.name),
            grp.items.clone(),
            sec.view_type == ViewType::Grid,
            st.lang,
        )
    };
    open_reader_with_items(state, &title, &chapters, is_grid, lang);
}

fn open_reader_with_items(
    state: &SharedState,
    title: &str,
    items: &[Item],
    is_grid: bool,
    lang: yaznot_core::i18n::Lang,
) {
    dom::set_text("reader-book-title", title);
    dom::set_text("reader-progress", "0%");
    if let Some(bar) = dom::html_by_id("reader-progress-bar") {
        let _ = bar.style().set_property("width", "0%");
    }

    let mut html = String::new();
    let label_word = if is_grid {
        lang.pick("Bölüm", "Chapter")
    } else {
        lang.pick("Öğe", "Item")
    };
    if items.is_empty() {
        html.push_str(&format!(
            r#"<p class="reader-empty">{}</p>"#,
            escape_html_simple(lang.pick("Henüz öğe yok.", "No items yet."))
        ));
    } else {
        let empty_note = lang.pick(
            "(Bu öğe henüz yazılmamış.)",
            "(This item has not been written yet.)",
        );
        for (i, it) in items.iter().enumerate() {
            let body = sanitize_html(&it.content);
            let body_html = if body.trim().is_empty() {
                format!(
                    r#"<p class="reader-empty-chapter">{}</p>"#,
                    escape_html_simple(empty_note)
                )
            } else {
                body
            };
            html.push_str(&format!(
                r#"<article class="reader-chapter"><div class="reader-chapter-label">{label_word} {}</div><h2 class="reader-chapter-title">{}</h2><div class="reader-chapter-content">{body_html}</div></article>"#,
                i + 1,
                escape_html_simple(&it.title)
            ));
        }
    }

    dom::set_html("reader-content", &html);
    if let Some(rv) = dom::by_id("book-reader-view") {
        let _ = rv.class_list().remove_1("hidden");
        let _ = rv.class_list().remove_1("reader-bar-hidden");
    }
    dom::push_back_sentinel();
    if let Some(rb) = dom::html_by_id("reader-body") {
        rb.set_scroll_top(0);
        let pct = if rb.scroll_height() <= rb.client_height() {
            100
        } else {
            0
        };
        dom::set_text("reader-progress", &format!("{pct}%"));
        if let Some(bar) = dom::html_by_id("reader-progress-bar") {
            let _ = bar.style().set_property("width", &format!("{pct}%"));
        }
    }
    let mut st = state.borrow_mut();
    st.reader_open = true;
    st.reader_bar_hidden = false;
}

pub fn close_reader(state: &SharedState) {
    dom::set_hidden("book-reader-view", true);
    dom::set_html("reader-content", "");
    let mut st = state.borrow_mut();
    st.reader_open = false;
    st.reader_bar_hidden = false;
    drop(st);
    crate::shortcuts::trigger_v8_gc();
}

pub fn setup_reader_events(state: &SharedState) {
    let st_ex = state.clone();
    dom::on_click_id("btn-exit-reader", move |_| close_reader(&st_ex));

    let last_top = Rc::new(RefCell::new(0i32));
    if let Some(rb) = dom::by_id("reader-body") {
        let rb_ref = rb.clone();
        let lt = last_top.clone();
        let st_sc = state.clone();
        dom::on_event(rb.as_ref(), "scroll", move |_| {
            let top = rb_ref.scroll_top();
            let max = (rb_ref.scroll_height() - rb_ref.client_height()).max(1);
            let pct = ((top as f64 / max as f64) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u32;
            dom::set_text("reader-progress", &format!("{pct}%"));
            if let Some(bar) = dom::html_by_id("reader-progress-bar") {
                let _ = bar.style().set_property("width", &format!("{pct}%"));
            }

            let prev = *lt.borrow();
            let delta = top - prev;
            *lt.borrow_mut() = top;
            if let Some(rv) = dom::by_id("book-reader-view") {
                if delta > 8 && top > 72 {
                    let _ = rv.class_list().add_1("reader-bar-hidden");
                    st_sc.borrow_mut().reader_bar_hidden = true;
                } else if delta < -8 {
                    let _ = rv.class_list().remove_1("reader-bar-hidden");
                    st_sc.borrow_mut().reader_bar_hidden = false;
                }
            }
        });

        let st_tap = state.clone();
        dom::on_event(rb.as_ref(), "click", move |e| {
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
                return;
            }
            if let Ok(Some(sel)) = dom::window().get_selection()
                && !sel.is_collapsed()
            {
                return;
            }
            if let Some(rv) = dom::by_id("book-reader-view") {
                let hidden = !st_tap.borrow().reader_bar_hidden;
                st_tap.borrow_mut().reader_bar_hidden = hidden;
                let _ = if hidden {
                    rv.class_list().add_1("reader-bar-hidden")
                } else {
                    rv.class_list().remove_1("reader-bar-hidden")
                };
            }
        });
    }
}
