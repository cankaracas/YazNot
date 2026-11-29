//! Section, Group, and Bulk Selection views + Turkish in-section/in-group live search.

use wasm_bindgen::JsCast;
use web_sys::MouseEvent;

use yaznot_cloud::js_err::now_ms;
use yaznot_cloud::native_bridge;
use yaznot_core::html::html_to_text;
use yaznot_core::i18n;
use yaznot_core::models::{
    Item, Section, SectionStructure, TrashEntry, TrashType, ViewType, generate_uid,
};
use yaznot_core::text::{escape_html_simple, tr_lower};

use crate::dom;
use crate::state::{
    ActiveView, AppState, ModalPromptKind, ShareTarget, SharedState, persist_sections_async,
};
use crate::ui::shell::{
    bind_context_trigger, close_all_dropdown_menus, show_confirm, show_context_menu, show_toast,
    undo_trash_by_id,
};

pub fn open_section(state: &SharedState, sec_id: &str) {
    if state.borrow().active_view == ActiveView::Editor {
        crate::ui::editor::flush_editor_save(state);
    }
    exit_selection_mode(state);
    {
        let mut st = state.borrow_mut();
        st.active_section_id = Some(sec_id.to_string());
        st.active_group_id = None;
        st.active_item_id = None;
        st.active_view = ActiveView::Section;
    }
    if let Some(s) = dom::input_by_id("search-items") {
        s.set_value("");
    }
    crate::ui::shell::render_sidebar(state);
    render_current_view(state);
}

pub fn open_group(state: &SharedState, sec_id: &str, grp_id: &str) {
    exit_selection_mode(state);
    {
        let mut st = state.borrow_mut();
        st.active_section_id = Some(sec_id.to_string());
        st.active_group_id = Some(grp_id.to_string());
        st.active_item_id = None;
        st.active_view = ActiveView::Group;
    }
    if let Some(s) = dom::input_by_id("group-search") {
        s.set_value("");
    }
    render_current_view(state);
}

pub fn render_current_view(state: &SharedState) {
    let view = {
        let mut st = state.borrow_mut();
        if st.visible_sections().is_empty() && st.active_view != ActiveView::Editor {
            st.active_view = ActiveView::Empty;
        } else if st.active_view == ActiveView::Empty && !st.visible_sections().is_empty() {
            st.active_section_id = st.visible_sections().first().map(|s| s.id.clone());
            st.active_view = ActiveView::Section;
        }
        st.active_view
    };

    dom::set_hidden("sections-empty-view", view != ActiveView::Empty);
    dom::set_hidden("section-view", view != ActiveView::Section);
    dom::set_hidden("group-view", view != ActiveView::Group);
    dom::set_hidden("item-editor-view", view != ActiveView::Editor);
    dom::toggle_body_class("view-group", view == ActiveView::Group);
    dom::toggle_body_class("editing", view == ActiveView::Editor);

    match view {
        ActiveView::Empty => {}
        ActiveView::Section => render_section_view(state),
        ActiveView::Group => render_group_view(state),
        ActiveView::Editor => {}
    }
}

fn render_section_view(state: &SharedState) {
    let query = dom::input_by_id("search-items")
        .map(|i| tr_lower(&i.value()))
        .unwrap_or_default();

    let (sec_id, name, icon, is_grouped, view_type, sub_text, groups, items, lang, sel_mode) = {
        let st = state.borrow();
        let Some(sid) = st.active_section_id.as_deref() else {
            return;
        };
        let Some(sec) = st.find_section(sid) else {
            return;
        };
        let is_grouped = sec.structure == SectionStructure::Grouped;
        let sub = if is_grouped {
            i18n::fmt_grouped_sub(st.lang, sec.group_count(), sec.note_count())
        } else {
            i18n::fmt_notes(st.lang, sec.note_count())
        };
        (
            sec.id.clone(),
            sec.name.clone(),
            sec.icon.clone(),
            is_grouped,
            sec.view_type,
            sub,
            sec.groups.clone().unwrap_or_default(),
            sec.items.clone().unwrap_or_default(),
            st.lang,
            st.selection_mode,
        )
    };

    dom::set_text("section-icon-display", &icon);
    dom::set_text("section-title", &name);
    dom::set_text("section-sub", &sub_text);
    dom::set_attr(
        "search-items",
        "placeholder",
        &if lang == i18n::Lang::Tr {
            format!("{name} içinde ara")
        } else {
            format!("Search in {name}")
        },
    );
    dom::set_text(
        "lbl-new-item",
        if is_grouped {
            lang.pick("Yeni grup", "New group")
        } else {
            lang.pick("Yeni öğe", "New item")
        },
    );
    dom::set_hidden("section-search-wrap", is_grouped);
    dom::set_hidden("btn-select-items", is_grouped);
    dom::set_hidden("btn-import-section", is_grouped);
    dom::set_text(
        "lbl-select-sec",
        if sel_mode {
            lang.pick("Bitti", "Done")
        } else {
            lang.pick("Seç", "Select")
        },
    );

    let Some(container) = dom::by_id("items-container") else {
        return;
    };
    container.set_inner_html("");

    if is_grouped {
        container.set_class_name("grid-container");
        let mut groups = groups;
        groups.sort_by_key(|g| g.sort_order);
        if groups.is_empty() {
            container.set_inner_html(&format!(
                r#"<div class="empty-state">{}</div>"#,
                escape_html_simple(lang.pick(
                    "Bu bölümde henüz grup yok. Yukarıdaki “Yeni grup” butonuna tıklayarak başlayın.",
                    "No groups in this section yet. Use “New group” above to start."
                ))
            ));
            return;
        }
        let frag = dom::document().create_document_fragment();
        for grp in groups {
            let card = dom::create_el("div", "book-card group-card");
            let _ = card.set_attribute("data-gid", &grp.id);
            card.set_inner_html(&format!(
                r#"<div class="book-card-title">{} {}</div><div class="book-card-meta">{}</div><button type="button" class="book-card-delete" aria-label="Sil">×</button>"#,
                escape_html_simple(&grp.icon),
                escape_html_simple(&grp.name),
                escape_html_simple(&i18n::fmt_items(lang, grp.items.len()))
            ));
            let st_op = state.clone();
            let sid_op = sec_id.clone();
            let gid_op = grp.id.clone();
            dom::on_event(card.as_ref(), "click", move |_| {
                open_group(&st_op, &sid_op, &gid_op);
            });
            if let Ok(Some(del_btn)) = card.query_selector(".book-card-delete") {
                let st_d = state.clone();
                let sid_d = sec_id.clone();
                let gid_d = grp.id.clone();
                dom::on_event(del_btn.as_ref(), "click", move |e| {
                    e.stop_propagation();
                    delete_group_with_confirm(&st_d, &sid_d, &gid_d);
                });
            }
            let st_ctx = state.clone();
            let sid_c = sec_id.clone();
            let gid_c = grp.id.clone();
            bind_context_trigger(&card, move |x, y| {
                open_group_context_menu(&st_ctx, &sid_c, &gid_c, x, y);
            });
            let _ = frag.append_child(&card);
        }
        let _ = container.append_child(&frag);
        return;
    }

    render_items_list(state, &container, &sec_id, None, &items, view_type, &query);
}

fn render_group_view(state: &SharedState) {
    let query = dom::input_by_id("group-search")
        .map(|i| tr_lower(&i.value()))
        .unwrap_or_default();

    let (sec_id, grp_id, parent_label, grp_name, view_type, items, lang, sel_mode) = {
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
            sec.id.clone(),
            grp.id.clone(),
            format!("{} {}", sec.icon, sec.name),
            grp.name.clone(),
            sec.view_type,
            grp.items.clone(),
            st.lang,
            st.selection_mode,
        )
    };

    dom::set_text("group-parent", &parent_label);
    dom::set_text("group-title", &grp_name);
    dom::set_attr(
        "group-search",
        "placeholder",
        &if lang == i18n::Lang::Tr {
            format!("{grp_name} içinde ara")
        } else {
            format!("Search in {grp_name}")
        },
    );
    dom::set_text("lbl-new-grp-item", lang.pick("Yeni öğe", "New item"));
    dom::set_text(
        "lbl-select-grp",
        if sel_mode {
            lang.pick("Bitti", "Done")
        } else {
            lang.pick("Seç", "Select")
        },
    );

    if let Some(container) = dom::by_id("group-items-container") {
        render_items_list(
            state,
            &container,
            &sec_id,
            Some(&grp_id),
            &items,
            view_type,
            &query,
        );
    }
}

fn render_items_list(
    state: &SharedState,
    container: &web_sys::Element,
    sec_id: &str,
    grp_id: Option<&str>,
    items: &[Item],
    view_type: ViewType,
    query: &str,
) {
    let (lang, sel_mode, selected_ids) = {
        let st = state.borrow();
        (st.lang, st.selection_mode, st.selected_ids.clone())
    };
    container.set_inner_html("");
    container.set_class_name(if view_type == ViewType::Grid {
        "grid-container"
    } else {
        "list-container"
    });

    let filtered: Vec<(&Item, String)> = items
        .iter()
        .filter_map(|it| {
            let plain = if view_type == ViewType::List || !query.is_empty() {
                html_to_text(&it.content)
            } else {
                String::new()
            };
            if !query.is_empty() {
                let title_l = tr_lower(&it.title);
                if !title_l.contains(query) && !tr_lower(&plain).contains(query) {
                    return None;
                }
            }
            Some((it, plain))
        })
        .collect();

    if filtered.is_empty() {
        let msg = if !query.is_empty() {
            lang.pick("Aramanızla eşleşen öğe bulunamadı.", "No items match your search.")
        } else if grp_id.is_some() {
            lang.pick(
                "Bu grupta henüz öğe yok. Yukarıdaki “+ Yeni Öğe” butonuna tıklayarak başlayın.",
                "No items in this group yet. Use “+ New item” above to start.",
            )
        } else {
            lang.pick(
                "Burada henüz öğe yok. Yukarıdaki “+ Yeni Öğe” butonuna tıklayarak başlayın.",
                "No items here yet. Use “+ New item” above to start.",
            )
        };
        container.set_inner_html(&format!(r#"<div class="empty-state">{}</div>"#, escape_html_simple(msg)));
        return;
    }

    let frag = dom::document().create_document_fragment();
    for (idx, (it, plain)) in filtered.iter().enumerate() {
        let checked = selected_ids.contains(&it.id);
        let base_cls = if view_type == ViewType::Grid {
            "book-card"
        } else {
            "item"
        };
        let mut cls = base_cls.to_string();
        if sel_mode {
            cls.push_str(" selectable");
        }
        if checked {
            cls.push_str(" selected");
        }
        let el = dom::create_el("div", &cls);
        let _ = el.set_attribute("data-id", &it.id);

        let check_html = if sel_mode {
            format!(
                r#"<input type="checkbox" class="item-check" {} />"#,
                if checked { "checked" } else { "" }
            )
        } else {
            String::new()
        };

        if view_type == ViewType::Grid {
            let words = yaznot_core::html::count_words_in_html(&it.content);
            el.set_inner_html(&format!(
                r#"{check_html}<div class="book-card-title">{}</div><div class="book-card-meta">{}</div><button type="button" class="book-card-delete" aria-label="Sil">×</button>"#,
                escape_html_simple(&it.title),
                escape_html_simple(&i18n::fmt_words(lang, words))
            ));
        } else {
            let preview: String = plain.chars().take(60).collect();
            let preview = if plain.chars().count() > 60 {
                format!("{preview}…")
            } else {
                preview
            };
            el.set_inner_html(&format!(
                r#"{check_html}<div class="item-main"><div class="item-title">{}</div><div class="item-preview">{}</div></div><button type="button" class="item-delete" aria-label="Sil">×</button>"#,
                escape_html_simple(&it.title),
                escape_html_simple(&preview)
            ));
        }

        let st_cl = state.clone();
        let sid_cl = sec_id.to_string();
        let gid_cl = grp_id.map(str::to_string);
        let iid_cl = it.id.clone();
        dom::on_event(el.as_ref(), "click", move |e| {
            let sel = st_cl.borrow().selection_mode;
            if sel {
                let shift = e.dyn_ref::<MouseEvent>().map(|m| m.shift_key()).unwrap_or(false);
                toggle_item_selected(&st_cl, &iid_cl, idx, shift);
            } else {
                crate::ui::editor::open_item_editor(&st_cl, &sid_cl, gid_cl.as_deref(), &iid_cl);
            }
        });

        let del_sel = if view_type == ViewType::Grid {
            ".book-card-delete"
        } else {
            ".item-delete"
        };
        if let Ok(Some(del_btn)) = el.query_selector(del_sel) {
            let st_d = state.clone();
            let sid_d = sec_id.to_string();
            let gid_d = grp_id.map(str::to_string);
            let iid_d = it.id.clone();
            dom::on_event(del_btn.as_ref(), "click", move |e| {
                e.stop_propagation();
                delete_item_immediate(&st_d, &sid_d, gid_d.as_deref(), &iid_d);
            });
        }

        // Right-click / long-press opens the documented note menu (open, rename,
        // share, move, delete). Without it a note can only be deleted from the
        // hover-only × button.
        let st_ctx = state.clone();
        let sid_ctx = sec_id.to_string();
        let gid_ctx = grp_id.map(str::to_string);
        let iid_ctx = it.id.clone();
        bind_context_trigger(&el, move |x, y| {
            open_item_context_menu(&st_ctx, &sid_ctx, gid_ctx.as_deref(), &iid_ctx, x, y);
        });

        let _ = frag.append_child(&el);
    }
    let _ = container.append_child(&frag);
}

/// Moves an item out of its section or group into the trash list. This is pure
/// state work so host tests can exercise the delete path without a DOM.
pub fn take_item_for_trash(
    sections: &mut [Section],
    trash: &mut Vec<TrashEntry>,
    sec_id: &str,
    grp_id: Option<&str>,
    item_id: &str,
    trash_id: String,
    now: u64,
) -> Option<String> {
    let removed = if let Some(gid) = grp_id {
        sections.iter_mut().find(|s| s.id == sec_id).and_then(|s| {
            s.groups
                .as_mut()
                .and_then(|gs| gs.iter_mut().find(|g| g.id == gid))
                .and_then(|g| {
                    let pos = g.items.iter().position(|i| i.id == item_id)?;
                    Some((pos, g.name.clone(), g.items.remove(pos)))
                })
        })
    } else {
        sections.iter_mut().find(|s| s.id == sec_id).and_then(|s| {
            s.items.as_mut().and_then(|items| {
                let pos = items.iter().position(|i| i.id == item_id)?;
                Some((pos, String::new(), items.remove(pos)))
            })
        })
    };
    let (index, group_name, item) = removed?;
    let (section_name, section_icon) = sections
        .iter()
        .find(|s| s.id == sec_id)
        .map(|s| (s.name.clone(), s.icon.clone()))
        .unwrap_or_default();
    trash.insert(
        0,
        TrashEntry {
            id: trash_id.clone(),
            entry_type: TrashType::Item,
            deleted_at: now,
            payload: serde_json::to_value(&item).unwrap_or(serde_json::Value::Null),
            section_id: Some(sec_id.to_string()),
            section_name,
            section_icon,
            group_id: grp_id.map(str::to_string),
            group_name,
            index: index as i64,
        },
    );
    Some(trash_id)
}

pub fn delete_item_immediate(state: &SharedState, sec_id: &str, grp_id: Option<&str>, item_id: &str) {
    let (lang, removed) = {
        let mut guard = state.borrow_mut();
        let st = &mut *guard;
        let lang = st.lang;
        let tid = st.uid("tr");
        let now = now_ms() as u64;
        let removed = take_item_for_trash(
            &mut st.sections,
            &mut st.trash,
            sec_id,
            grp_id,
            item_id,
            tid,
            now,
        );
        if removed.is_some() {
            st.persist_trash();
        }
        (lang, removed)
    };
    let Some(entry_id) = removed else {
        return;
    };
    persist_sections_async(state);
    crate::ui::shell::render_sidebar(state);
    render_current_view(state);
    let st_u = state.clone();
    show_toast(
        lang.pick("Not geri dönüşüme taşındı", "Note moved to trash"),
        Some("warning"),
        Some((
            lang.pick("Geri Al", "Undo"),
            Box::new(move || undo_trash_by_id(&st_u, &entry_id)),
        )),
    );
}

fn delete_group_with_confirm(state: &SharedState, sec_id: &str, grp_id: &str) {
    let (lang, gname) = {
        let st = state.borrow();
        let name = st.find_group(sec_id, grp_id).map(|g| g.name.clone()).unwrap_or_default();
        (st.lang, name)
    };
    let st_c = state.clone();
    let sid_c = sec_id.to_string();
    let gid_c = grp_id.to_string();
    show_confirm(
        lang,
        lang.pick("Grubu Geri Dönüşüme Taşı", "Move group to trash"),
        &format!("“{gname}” {}", lang.pick("geri dönüşüm kutusuna taşınacak.", "will be moved to trash.")),
        lang.pick("Geri Dönüşüme Taşı", "Move to trash"),
        true,
        move || {
            let entry_id = {
                let mut st = st_c.borrow_mut();
                let sec_name = st.find_section(&sid_c).map(|s| s.name.clone()).unwrap_or_default();
                let sec_icon = st.find_section(&sid_c).map(|s| s.icon.clone()).unwrap_or_default();
                let removed = st.find_section_mut(&sid_c).and_then(|s| s.groups.as_mut()).and_then(|gs| {
                    let pos = gs.iter().position(|g| g.id == gid_c)?;
                    Some((pos, gs.remove(pos)))
                });
                let Some((pos, grp)) = removed else {
                    return;
                };
                let tid = st.uid("tr");
                st.trash.insert(
                    0,
                    TrashEntry {
                        id: tid.clone(),
                        entry_type: TrashType::Group,
                        deleted_at: now_ms() as u64,
                        payload: serde_json::to_value(&grp).unwrap_or(serde_json::Value::Null),
                        section_id: Some(sid_c.clone()),
                        section_name: sec_name,
                        section_icon: sec_icon,
                        group_id: Some(grp.id.clone()),
                        group_name: grp.name.clone(),
                        index: pos as i64,
                    },
                );
                st.persist_trash();
                if st.active_group_id.as_deref() == Some(gid_c.as_str()) {
                    st.active_group_id = None;
                    st.active_view = ActiveView::Section;
                }
                tid
            };
            persist_sections_async(&st_c);
            crate::ui::shell::render_sidebar(&st_c);
            render_current_view(&st_c);
            let st_u = st_c.clone();
            show_toast(
                lang.pick("Grup geri dönüşüme taşındı", "Group moved to trash"),
                Some("warning"),
                Some((
                    lang.pick("Geri Al", "Undo"),
                    Box::new(move || undo_trash_by_id(&st_u, &entry_id)),
                )),
            );
        },
    );
}

fn open_group_context_menu(state: &SharedState, sec_id: &str, grp_id: &str, x: f64, y: f64) {
    let lang = state.borrow().lang;
    let s1 = state.clone();
    let sid1 = sec_id.to_string();
    let gid1 = grp_id.to_string();
    let s2 = state.clone();
    let sid2 = sec_id.to_string();
    let gid2 = grp_id.to_string();
    let s3 = state.clone();
    let sid3 = sec_id.to_string();
    let gid3 = grp_id.to_string();
    let s4 = state.clone();
    let sid4 = sec_id.to_string();
    let gid4 = grp_id.to_string();

    show_context_menu(
        x,
        y,
        vec![
            (lang.pick("Aç", "Open"), false, Box::new(move || open_group(&s1, &sid1, &gid1))),
            (
                lang.pick("Yeniden Adlandır", "Rename"),
                false,
                Box::new(move || {
                    crate::ui::modals::open_prompt(
                        &s2,
                        ModalPromptKind::RenameGroup {
                            section_id: sid2,
                            group_id: gid2,
                        },
                    )
                }),
            ),
            (
                lang.pick("Paylaş", "Share"),
                false,
                Box::new(move || {
                    crate::ui::modals::open_share_send(
                        &s3,
                        ShareTarget::Group {
                            section_id: sid3,
                            group_id: gid3,
                        },
                    )
                }),
            ),
            (
                lang.pick("Sil", "Delete"),
                true,
                Box::new(move || delete_group_with_confirm(&s4, &sid4, &gid4)),
            ),
        ],
    );
}

fn open_item_context_menu(
    state: &SharedState,
    sec_id: &str,
    grp_id: Option<&str>,
    item_id: &str,
    x: f64,
    y: f64,
) {
    let lang = state.borrow().lang;

    let s1 = state.clone();
    let sid1 = sec_id.to_string();
    let gid1 = grp_id.map(str::to_string);
    let iid1 = item_id.to_string();

    let s2 = state.clone();
    let sid2 = sec_id.to_string();
    let gid2 = grp_id.map(str::to_string);
    let iid2 = item_id.to_string();

    let s3 = state.clone();
    let sid3 = sec_id.to_string();
    let gid3 = grp_id.map(str::to_string);
    let iid3 = item_id.to_string();

    let s4 = state.clone();
    let iid4 = item_id.to_string();

    let s5 = state.clone();
    let sid5 = sec_id.to_string();
    let gid5 = grp_id.map(str::to_string);
    let iid5 = item_id.to_string();

    show_context_menu(
        x,
        y,
        vec![
            (
                lang.pick("Aç", "Open"),
                false,
                Box::new(move || {
                    crate::ui::editor::open_item_editor(&s1, &sid1, gid1.as_deref(), &iid1);
                }),
            ),
            (
                lang.pick("Yeniden Adlandır", "Rename"),
                false,
                Box::new(move || {
                    crate::ui::modals::open_prompt(
                        &s2,
                        ModalPromptKind::RenameItem {
                            section_id: sid2,
                            group_id: gid2,
                            item_id: iid2,
                        },
                    );
                }),
            ),
            (
                lang.pick("Paylaş", "Share"),
                false,
                Box::new(move || {
                    crate::ui::modals::open_share_send(
                        &s3,
                        ShareTarget::Item {
                            section_id: sid3,
                            group_id: gid3,
                            item_id: iid3,
                        },
                    );
                }),
            ),
            (
                lang.pick("Taşı", "Move"),
                false,
                Box::new(move || {
                    {
                        let mut st = s4.borrow_mut();
                        st.selected_ids.clear();
                        st.selected_ids.insert(iid4.clone());
                        st.last_selected_index = None;
                    }
                    crate::ui::modals::open_move_modal(&s4);
                }),
            ),
            (
                lang.pick("Sil", "Delete"),
                true,
                Box::new(move || {
                    delete_item_immediate(&s5, &sid5, gid5.as_deref(), &iid5);
                }),
            ),
        ],
    );
}

pub fn toggle_selection_mode(state: &SharedState) {
    let active = {
        let mut st = state.borrow_mut();
        st.selection_mode = !st.selection_mode;
        st.selected_ids.clear();
        st.last_selected_index = None;
        st.selection_mode
    };
    dom::toggle_body_class("bulk-active", active);
    dom::set_hidden("bulk-bar", !active);
    update_bulk_count(state);
    render_current_view(state);
}

pub fn exit_selection_mode(state: &SharedState) {
    let was = {
        let mut st = state.borrow_mut();
        let w = st.selection_mode;
        st.selection_mode = false;
        st.selected_ids.clear();
        st.last_selected_index = None;
        w
    };
    if was {
        dom::toggle_body_class("bulk-active", false);
        dom::set_hidden("bulk-bar", true);
        render_current_view(state);
    }
}

fn current_visible_item_ids(st: &AppState) -> Vec<String> {
    let Some(sid) = st.active_section_id.as_deref() else {
        return Vec::new();
    };
    let items = if let Some(gid) = st.active_group_id.as_deref() {
        st.find_group(sid, gid).map(|g| &g.items[..]).unwrap_or(&[])
    } else {
        st.find_section(sid).and_then(|s| s.items.as_deref()).unwrap_or(&[])
    };
    items.iter().map(|i| i.id.clone()).collect()
}

fn toggle_item_selected(state: &SharedState, item_id: &str, idx: usize, shift: bool) {
    {
        let mut st = state.borrow_mut();
        let ids = current_visible_item_ids(&st);
        if shift && let Some(prev) = st.last_selected_index {
            let (lo, hi) = if prev <= idx { (prev, idx) } else { (idx, prev) };
            for id in ids.iter().skip(lo).take(hi - lo + 1) {
                st.selected_ids.insert(id.clone());
            }
        } else if st.selected_ids.contains(item_id) {
            st.selected_ids.remove(item_id);
        } else {
            st.selected_ids.insert(item_id.to_string());
        }
        st.last_selected_index = Some(idx);
    }
    update_bulk_count(state);
    render_current_view(state);
}

pub fn select_all_visible(state: &SharedState) {
    {
        let mut st = state.borrow_mut();
        let ids = current_visible_item_ids(&st);
        for id in ids {
            st.selected_ids.insert(id);
        }
    }
    update_bulk_count(state);
    render_current_view(state);
}

fn update_bulk_count(state: &SharedState) {
    let st = state.borrow();
    dom::set_text("bulk-count", &i18n::fmt_selected(st.lang, st.selected_ids.len()));
}

pub fn setup_views_events(state: &SharedState) {
    let st_s = state.clone();
    if let Some(inp) = dom::by_id("search-items") {
        dom::on_event(inp.as_ref(), "input", move |_| render_section_view(&st_s));
    }
    let st_gs = state.clone();
    if let Some(inp) = dom::by_id("group-search") {
        dom::on_event(inp.as_ref(), "input", move |_| render_group_view(&st_gs));
    }

    let st_st = state.clone();
    dom::on_click_id("section-title", move |_| {
        let sid = st_st.borrow().active_section_id.clone();
        if let Some(sid) = sid {
            crate::ui::modals::open_prompt(&st_st, ModalPromptKind::RenameSection(sid));
        }
    });
    let st_gt = state.clone();
    dom::on_click_id("group-title", move |_| {
        let (sid, gid) = {
            let st = st_gt.borrow();
            (st.active_section_id.clone(), st.active_group_id.clone())
        };
        if let (Some(section_id), Some(group_id)) = (sid, gid) {
            crate::ui::modals::open_prompt(
                &st_gt,
                ModalPromptKind::RenameGroup {
                    section_id,
                    group_id,
                },
            );
        }
    });

    let st_back = state.clone();
    dom::on_click_id("btn-back-to-section", move |_| {
        let sid = st_back.borrow().active_section_id.clone();
        if let Some(sid) = sid {
            open_section(&st_back, &sid);
        }
    });

    let st_ni = state.clone();
    dom::on_click_id("btn-new-item", move |_| {
        let (sid, is_grouped) = {
            let st = st_ni.borrow();
            let sid = st.active_section_id.clone();
            let grp = sid
                .as_deref()
                .and_then(|id| st.find_section(id))
                .is_some_and(|s| s.structure == SectionStructure::Grouped);
            (sid, grp)
        };
        if let Some(section_id) = sid {
            if is_grouped {
                crate::ui::modals::open_prompt(&st_ni, ModalPromptKind::NewGroup(section_id));
            } else {
                crate::ui::modals::open_prompt(
                    &st_ni,
                    ModalPromptKind::NewItem {
                        section_id,
                        group_id: None,
                    },
                );
            }
        }
    });

    let st_ngi = state.clone();
    dom::on_click_id("btn-new-group-item", move |_| {
        let (sid, gid) = {
            let st = st_ngi.borrow();
            (st.active_section_id.clone(), st.active_group_id.clone())
        };
        if let (Some(section_id), Some(gid)) = (sid, gid) {
            crate::ui::modals::open_prompt(
                &st_ngi,
                ModalPromptKind::NewItem {
                    section_id,
                    group_id: Some(gid),
                },
            );
        }
    });

    // Section & Group More menus
    let st_rs = state.clone();
    dom::on_click_id("btn-read-section", move |_| {
        close_all_dropdown_menus();
        crate::ui::reader::open_reader_section(&st_rs);
    });
    let st_rg = state.clone();
    dom::on_click_id("btn-read-group", move |_| {
        close_all_dropdown_menus();
        crate::ui::reader::open_reader_group(&st_rg);
    });
    let st_si = state.clone();
    dom::on_click_id("btn-select-items", move |_| {
        close_all_dropdown_menus();
        toggle_selection_mode(&st_si);
    });
    let st_sg = state.clone();
    dom::on_click_id("btn-select-group-items", move |_| {
        close_all_dropdown_menus();
        toggle_selection_mode(&st_sg);
    });
    let st_ims = state.clone();
    dom::on_click_id("btn-import-section", move |_| {
        close_all_dropdown_menus();
        crate::ui::modals::start_import_flow(&st_ims);
    });
    let st_img = state.clone();
    dom::on_click_id("btn-import-group", move |_| {
        close_all_dropdown_menus();
        crate::ui::modals::start_import_flow(&st_img);
    });
    let st_es = state.clone();
    dom::on_click_id("btn-export-section-md", move |_| {
        close_all_dropdown_menus();
        let sid = st_es.borrow().active_section_id.clone();
        if let Some(sid) = sid {
            crate::ui::modals::export_section_md(&st_es, &sid);
        }
    });
    let st_eg = state.clone();
    dom::on_click_id("btn-export-group-md", move |_| {
        close_all_dropdown_menus();
        let (sid, gid) = {
            let st = st_eg.borrow();
            (st.active_section_id.clone(), st.active_group_id.clone())
        };
        if let (Some(s), Some(g)) = (sid, gid) {
            crate::ui::modals::export_group_md(&st_eg, &s, &g);
        }
    });
    let st_edsec = state.clone();
    dom::on_click_id("btn-edit-section", move |_| {
        close_all_dropdown_menus();
        let sid = st_edsec.borrow().active_section_id.clone();
        if let Some(sid) = sid {
            crate::ui::modals::open_section_modal(&st_edsec, Some(sid));
        }
    });
    let st_hsec = state.clone();
    dom::on_click_id("btn-hide-section", move |_| {
        close_all_dropdown_menus();
        let sid = st_hsec.borrow().active_section_id.clone();
        if let Some(sid) = sid {
            crate::ui::shell::hide_section(&st_hsec, &sid);
        }
    });
    let st_dsec = state.clone();
    dom::on_click_id("btn-delete-section", move |_| {
        close_all_dropdown_menus();
        let sid = st_dsec.borrow().active_section_id.clone();
        if let Some(sid) = sid {
            crate::ui::shell::delete_section_with_confirm(&st_dsec, &sid);
        }
    });
    let st_shg = state.clone();
    dom::on_click_id("btn-share-group", move |_| {
        close_all_dropdown_menus();
        let (sid, gid) = {
            let st = st_shg.borrow();
            (st.active_section_id.clone(), st.active_group_id.clone())
        };
        if let (Some(section_id), Some(group_id)) = (sid, gid) {
            crate::ui::modals::open_share_send(
                &st_shg,
                ShareTarget::Group {
                    section_id,
                    group_id,
                },
            );
        }
    });
    let st_dgrp = state.clone();
    dom::on_click_id("btn-delete-group", move |_| {
        close_all_dropdown_menus();
        let (sid, gid) = {
            let st = st_dgrp.borrow();
            (st.active_section_id.clone(), st.active_group_id.clone())
        };
        if let (Some(s), Some(g)) = (sid, gid) {
            delete_group_with_confirm(&st_dgrp, &s, &g);
        }
    });

    // Bulk bar
    let st_bsa = state.clone();
    dom::on_click_id("bulk-select-all", move |_| select_all_visible(&st_bsa));
    let st_bc = state.clone();
    dom::on_click_id("bulk-cancel", move |_| exit_selection_mode(&st_bc));
    let st_bm = state.clone();
    dom::on_click_id("bulk-move", move |_| crate::ui::modals::open_move_modal(&st_bm));
    let st_be = state.clone();
    dom::on_click_id("bulk-export", move |_| {
        let md = {
            let st = st_be.borrow();
            let Some(sid) = st.active_section_id.as_deref() else {
                return;
            };
            let items: Vec<&Item> = if let Some(gid) = st.active_group_id.as_deref() {
                st.find_group(sid, gid)
                    .map(|g| g.items.iter().filter(|i| st.selected_ids.contains(&i.id)).collect())
                    .unwrap_or_default()
            } else {
                st.find_section(sid)
                    .and_then(|s| s.items.as_ref())
                    .map(|v| v.iter().filter(|i| st.selected_ids.contains(&i.id)).collect())
                    .unwrap_or_default()
            };
            items
                .into_iter()
                .map(|it| format!("# {}\n\n{}", it.title, yaznot_core::html::html_to_markdown(&it.content)))
                .collect::<Vec<_>>()
                .join("\n\n---\n\n")
        };
        if !md.is_empty() {
            let lang = st_be.borrow().lang;
            wasm_bindgen_futures::spawn_local(async move {
                let res = if native_bridge::is_available() {
                    native_bridge::save_text_file("secilen-notlar", &md, "md").await
                } else {
                    native_bridge::download_blob_text(&md, "secilen-notlar.md", "text/markdown;charset=utf-8")
                };
                if let Ok(v) = res && v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
                    show_toast(lang.pick("Markdown olarak dışa aktarıldı", "Exported as Markdown"), Some("success"), None);
                }
            });
        }
    });
    let st_bd = state.clone();
    dom::on_click_id("bulk-delete", move |_| {
        let (lang, count, entry_ids) = {
            let mut st = st_bd.borrow_mut();
            let Some(sid) = st.active_section_id.clone() else {
                return;
            };
            let gid = st.active_group_id.clone();
            let selected = st.selected_ids.clone();
            if selected.is_empty() {
                return;
            }
            let sec_name = st.find_section(&sid).map(|s| s.name.clone()).unwrap_or_default();
            let sec_icon = st.find_section(&sid).map(|s| s.icon.clone()).unwrap_or_default();
            let grp_name = gid
                .as_deref()
                .and_then(|g| st.find_group(&sid, g))
                .map(|g| g.name.clone())
                .unwrap_or_default();
            let mut new_entries = Vec::new();
            let mut tids = Vec::new();
            let items_mut = if let Some(ref g) = gid {
                st.find_group_mut(&sid, g).map(|gr| &mut gr.items)
            } else {
                st.find_section_mut(&sid).and_then(|s| s.items.as_mut())
            };
            if let Some(vec) = items_mut {
                for i in (0..vec.len()).rev() {
                    if selected.contains(&vec[i].id) {
                        let it = vec.remove(i);
                        let tid = generate_uid("tr", now_ms() as u64);
                        tids.push(tid.clone());
                        new_entries.push(TrashEntry {
                            id: tid,
                            entry_type: TrashType::Item,
                            deleted_at: now_ms() as u64,
                            payload: serde_json::to_value(&it).unwrap_or(serde_json::Value::Null),
                            section_id: Some(sid.clone()),
                            section_name: sec_name.clone(),
                            section_icon: sec_icon.clone(),
                            group_id: gid.clone(),
                            group_name: grp_name.clone(),
                            index: i as i64,
                        });
                    }
                }
            }
            let cnt = new_entries.len();
            for e in new_entries.into_iter().rev() {
                st.trash.insert(0, e);
            }
            st.persist_trash();
            (st.lang, cnt, tids)
        };
        exit_selection_mode(&st_bd);
        persist_sections_async(&st_bd);
        crate::ui::shell::render_sidebar(&st_bd);
        render_current_view(&st_bd);
        let st_u = st_bd.clone();
        show_toast(
            &format!("{count} {}", lang.pick("not geri dönüşüme taşındı", "note(s) moved to trash")),
            Some("warning"),
            Some((
                lang.pick("Geri Al", "Undo"),
                Box::new(move || {
                    for id in entry_ids {
                        undo_trash_by_id(&st_u, &id);
                    }
                }),
            )),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use yaznot_core::models::Group;

    fn flat_section() -> Section {
        Section {
            id: "s1".into(),
            name: "Bölüm".into(),
            icon: "📚".into(),
            items: Some(vec![Item {
                id: "i1".into(),
                title: "Not".into(),
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    fn grouped_section() -> Section {
        Section {
            id: "s2".into(),
            name: "Grup Bölümü".into(),
            structure: SectionStructure::Grouped,
            groups: Some(vec![Group {
                id: "g1".into(),
                name: "Grup".into(),
                items: vec![Item {
                    id: "i2".into(),
                    title: "Grup notu".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    #[test]
    fn trashing_a_note_moves_it_to_the_trash() {
        let mut sections = vec![flat_section()];
        let mut trash = Vec::new();
        let id = take_item_for_trash(
            &mut sections,
            &mut trash,
            "s1",
            None,
            "i1",
            "tr1".into(),
            42,
        )
        .expect("note should be trashed");
        assert_eq!(id, "tr1");
        assert!(sections[0].items.as_ref().unwrap().is_empty());
        assert_eq!(trash.len(), 1);
        assert_eq!(trash[0].entry_type, TrashType::Item);
        assert_eq!(trash[0].section_name, "Bölüm");
        assert_eq!(trash[0].group_id, None);
        assert_eq!(trash[0].index, 0);
        assert_eq!(trash[0].deleted_at, 42);
        let payload: Item = serde_json::from_value(trash[0].payload.clone()).unwrap();
        assert_eq!(payload.title, "Not");
    }

    #[test]
    fn trashing_a_group_note_keeps_group_metadata() {
        let mut sections = vec![grouped_section()];
        let mut trash = Vec::new();
        take_item_for_trash(
            &mut sections,
            &mut trash,
            "s2",
            Some("g1"),
            "i2",
            "tr2".into(),
            7,
        )
        .expect("group note should be trashed");
        assert!(sections[0].groups.as_ref().unwrap()[0].items.is_empty());
        assert_eq!(trash[0].group_name, "Grup");
        assert_eq!(trash[0].group_id.as_deref(), Some("g1"));
    }

    #[test]
    fn trashing_an_unknown_note_changes_nothing() {
        let mut sections = vec![flat_section()];
        let mut trash = Vec::new();
        assert!(
            take_item_for_trash(
                &mut sections,
                &mut trash,
                "s1",
                None,
                "missing",
                "tr3".into(),
                1,
            )
            .is_none()
        );
        assert_eq!(sections[0].items.as_ref().unwrap().len(), 1);
        assert!(trash.is_empty());
    }
}
