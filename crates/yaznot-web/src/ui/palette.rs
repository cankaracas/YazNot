//! Global Ctrl+K Search Palette powered directly by in-memory `yaznot_core::search::SearchIndex`.

use std::cell::RefCell;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::KeyboardEvent;

use yaznot_core::html::html_to_text;
use yaznot_core::models::SectionStructure;
use yaznot_core::search::{SearchIndex, SearchInputItem};
use yaznot_core::text::escape_html_simple;

use crate::dom;
use crate::state::SharedState;

#[derive(Default)]
struct PaletteCache {
    items: Vec<SearchInputItem>,
    index: Option<SearchIndex>,
    matches: Vec<(usize, String)>,
    debounce_timer: Option<i32>,
    debounce_cb: Option<Closure<dyn FnMut()>>,
}

thread_local! {
    static CACHE: RefCell<PaletteCache> = RefCell::new(PaletteCache::default());
}

pub fn open_palette(state: &SharedState) {
    let items: Vec<SearchInputItem> = {
        let st = state.borrow();
        let mut out = Vec::new();
        for sec in st.visible_sections() {
            if sec.structure == SectionStructure::Grouped {
                if let Some(gs) = sec.groups.as_ref() {
                    for g in gs {
                        for it in &g.items {
                            out.push(SearchInputItem {
                                section_id: sec.id.clone(),
                                group_id: Some(g.id.clone()),
                                item_id: it.id.clone(),
                                title: it.title.clone(),
                                section_name: sec.name.clone(),
                                group_name: g.name.clone(),
                                icon: sec.icon.clone(),
                                text: html_to_text(&it.content),
                            });
                        }
                    }
                }
            } else if let Some(its) = sec.items.as_ref() {
                for it in its {
                    out.push(SearchInputItem {
                        section_id: sec.id.clone(),
                        group_id: None,
                        item_id: it.id.clone(),
                        title: it.title.clone(),
                        section_name: sec.name.clone(),
                        group_name: String::new(),
                        icon: sec.icon.clone(),
                        text: html_to_text(&it.content),
                    });
                }
            }
        }
        out
    };

    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.index = Some(SearchIndex::new(items.clone()));
        c.items = items;
    });
    {
        let mut st = state.borrow_mut();
        st.palette_open = true;
        st.palette_active_idx = 0;
    }
    dom::set_hidden("palette-overlay", false);
    if let Some(inp) = dom::input_by_id("palette-input") {
        inp.set_value("");
        let _ = inp.focus();
    }
    run_palette_query(state, "");
}

pub fn close_palette(state: &SharedState) {
    dom::set_hidden("palette-overlay", true);
    state.borrow_mut().palette_open = false;
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.index = None;
        c.items.clear();
        c.matches.clear();
    });
}

fn run_palette_query(state: &SharedState, raw_q: &str) {
    let lang = state.borrow().lang;
    let pairs: Vec<(usize, String)> = CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let Some(ref idx) = c.index else {
            return Vec::new();
        };
        let m: Vec<(usize, String)> = idx
            .query(raw_q, 40)
            .into_iter()
            .map(|r| (r.index, r.preview))
            .collect();
        c.matches = m.clone();
        m
    });
    state.borrow_mut().palette_active_idx = 0;

    let Some(res_el) = dom::by_id("palette-results") else {
        return;
    };
    res_el.set_inner_html("");
    if pairs.is_empty() {
        res_el.set_inner_html(&format!(
            r#"<div class="palette-empty">{}</div>"#,
            escape_html_simple(lang.pick("Sonuç bulunamadı.", "No results."))
        ));
        return;
    }

    CACHE.with(|c| {
        let c = c.borrow();
        for (row_idx, (item_idx, preview)) in pairs.iter().enumerate() {
            let Some(item) = c.items.get(*item_idx) else {
                continue;
            };
            let btn = dom::create_el(
                "button",
                if row_idx == 0 {
                    "palette-item active"
                } else {
                    "palette-item"
                },
            );
            let _ = btn.set_attribute("type", "button");
            let sub = if item.group_name.is_empty() {
                format!("{} {}", item.icon, item.section_name)
            } else {
                format!("{} {} / {}", item.icon, item.section_name, item.group_name)
            };
            let prev_html = if preview.is_empty() {
                String::new()
            } else {
                format!(r#"<div class="palette-item-preview">{}</div>"#, escape_html_simple(preview))
            };
            btn.set_inner_html(&format!(
                r#"<div class="palette-item-title">{}</div><div class="palette-item-sub">{}</div>{prev_html}"#,
                escape_html_simple(&item.title),
                escape_html_simple(&sub)
            ));
            let st_c = state.clone();
            let sid = item.section_id.clone();
            let gid = item.group_id.clone();
            let iid = item.item_id.clone();
            dom::on_event(btn.as_ref(), "click", move |_| {
                close_palette(&st_c);
                crate::ui::views::open_section(&st_c, &sid);
                if let Some(ref g) = gid {
                    crate::ui::views::open_group(&st_c, &sid, g);
                }
                crate::ui::editor::open_item_editor(&st_c, &sid, gid.as_deref(), &iid);
            });
            let _ = res_el.append_child(&btn);
        }
    });
}

fn highlight_active(idx: usize) {
    let Some(res_el) = dom::by_id("palette-results") else {
        return;
    };
    let children = res_el.children();
    for i in 0..children.length() {
        if let Some(el) = children.item(i) {
            let _ = if i as usize == idx {
                el.class_list().add_1("active")
            } else {
                el.class_list().remove_1("active")
            };
        }
    }
    if let Some(active) = children.item(idx as u32) {
        active.scroll_into_view_with_bool(false);
    }
}

pub fn setup_palette_events(state: &SharedState) {
    let st_ov = state.clone();
    if let Some(ov) = dom::by_id("palette-overlay") {
        let ov_ref = ov.clone();
        dom::on_event(ov.as_ref(), "click", move |e| {
            if e.target().as_ref() == Some(ov_ref.as_ref()) {
                close_palette(&st_ov);
            }
        });
    }

    if let Some(inp) = dom::by_id("palette-input") {
        let st_in = state.clone();
        let inp_ref = inp.clone();
        dom::on_event(inp.as_ref(), "input", move |_| {
            CACHE.with(|c| {
                let mut c = c.borrow_mut();
                if let Some(t) = c.debounce_timer.take() {
                    dom::window().clear_timeout_with_handle(t);
                }
                if c.debounce_cb.is_none() {
                    let st_t = st_in.clone();
                    let inp_t = inp_ref.clone();
                    let cb = Closure::<dyn FnMut()>::new(move || {
                        CACHE.with(|c| c.borrow_mut().debounce_timer = None);
                        let val = inp_t
                            .clone()
                            .dyn_into::<web_sys::HtmlInputElement>()
                            .map(|i| i.value())
                            .unwrap_or_default();
                        run_palette_query(&st_t, &val);
                    });
                    c.debounce_cb = Some(cb);
                }
                if let Some(cb) = c.debounce_cb.as_ref()
                    && let Ok(id) = dom::window().set_timeout_with_callback_and_timeout_and_arguments_0(
                        cb.as_ref().unchecked_ref(),
                        90,
                    )
                {
                    c.debounce_timer = Some(id);
                }
            });
        });

        let st_kd = state.clone();
        dom::on_event(inp.as_ref(), "keydown", move |e| {
            let Ok(ke) = e.dyn_into::<KeyboardEvent>() else {
                return;
            };
            let len = CACHE.with(|c| c.borrow().matches.len());
            if len == 0 {
                return;
            }
            match ke.key().as_str() {
                "ArrowDown" => {
                    ke.prevent_default();
                    let next = {
                        let mut st = st_kd.borrow_mut();
                        st.palette_active_idx = (st.palette_active_idx + 1) % len;
                        st.palette_active_idx
                    };
                    highlight_active(next);
                }
                "ArrowUp" => {
                    ke.prevent_default();
                    let prev = {
                        let mut st = st_kd.borrow_mut();
                        st.palette_active_idx = if st.palette_active_idx == 0 {
                            len - 1
                        } else {
                            st.palette_active_idx - 1
                        };
                        st.palette_active_idx
                    };
                    highlight_active(prev);
                }
                "Enter" => {
                    ke.prevent_default();
                    let active_idx = st_kd.borrow().palette_active_idx;
                    let target = CACHE.with(|c| {
                        let c = c.borrow();
                        let (item_idx, _) = c.matches.get(active_idx)?;
                        c.items.get(*item_idx).cloned()
                    });
                    if let Some(it) = target {
                        close_palette(&st_kd);
                        crate::ui::views::open_section(&st_kd, &it.section_id);
                        if let Some(ref g) = it.group_id {
                            crate::ui::views::open_group(&st_kd, &it.section_id, g);
                        }
                        crate::ui::editor::open_item_editor(
                            &st_kd,
                            &it.section_id,
                            it.group_id.as_deref(),
                            &it.item_id,
                        );
                    }
                }
                _ => {}
            }
        });
    }
}
