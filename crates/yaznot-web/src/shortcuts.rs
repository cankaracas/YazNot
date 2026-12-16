//! Global keyboard shortcuts (`Ctrl+K/S/\/Shift+H/Shift+F/N/A/F`, hierarchical `Escape`) + Desktop memory saver.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::KeyboardEvent;

use yaznot_cloud::js_err::now_ms;
use yaznot_cloud::native_bridge;

use crate::dom;
use crate::state::{ActiveView, SharedState};

pub fn setup_shortcuts(state: &SharedState) {
    let st_k = state.clone();
    dom::on_event(dom::document().as_ref(), "keydown", move |e| {
        let Ok(ke) = e.dyn_into::<KeyboardEvent>() else {
            return;
        };
        let ctrl = ke.ctrl_key() || ke.meta_key();
        let shift = ke.shift_key();
        let key = ke.key();
        let lower = key.to_lowercase();

        // Guard workspace shortcuts while auth overlay is open
        if dom::body().class_list().contains("auth-locked") {
            if key == "Escape" && st_k.borrow().auth_add_mode {
                ke.prevent_default();
                crate::ui::auth_view::close_auth_overlay();
            }
            return;
        }

        if ctrl && !shift && lower == "k" {
            ke.prevent_default();
            if st_k.borrow().palette_open {
                crate::ui::palette::close_palette(&st_k);
            } else {
                crate::ui::palette::open_palette(&st_k);
            }
            return;
        }
        if ctrl && !shift && lower == "s" {
            ke.prevent_default();
            if st_k.borrow().active_view == ActiveView::Editor {
                crate::ui::editor::flush_editor_save(&st_k);
            } else {
                crate::state::persist_sections_async(&st_k);
            }
            return;
        }
        if ctrl && (key == "\\" || key == "|" || ke.code() == "Backslash") {
            ke.prevent_default();
            let next = {
                let mut st = st_k.borrow_mut();
                st.settings.sidebar_hidden = !st.settings.sidebar_hidden;
                st.persist_settings();
                st.settings.sidebar_hidden
            };
            dom::toggle_body_class("sidebar-collapsed", next);
            return;
        }
        if ctrl && shift && lower == "h" {
            ke.prevent_default();
            crate::ui::modals::open_hidden_modal(&st_k);
            return;
        }
        if ctrl && shift && lower == "f" {
            ke.prevent_default();
            crate::ui::editor::toggle_focus_mode(&st_k);
            return;
        }
        let ui_blocked = {
            let st = st_k.borrow();
            st.palette_open || st.reader_open
        } || crate::ui::modals::any_modal_open();

        if !ui_blocked
            && ctrl
            && !shift
            && lower == "n"
            && st_k.borrow().active_view != ActiveView::Editor
        {
            ke.prevent_default();
            let view = st_k.borrow().active_view;
            if view == ActiveView::Group {
                if let Some(b) = dom::html_by_id("btn-new-group-item") {
                    b.click();
                }
            } else if view == ActiveView::Section
                && let Some(b) = dom::html_by_id("btn-new-item")
            {
                b.click();
            }
            return;
        }
        if !ui_blocked && ctrl && !shift && lower == "a" && st_k.borrow().selection_mode {
            ke.prevent_default();
            crate::ui::views::select_all_visible(&st_k);
            return;
        }
        if !ui_blocked
            && ctrl
            && !shift
            && lower == "f"
            && st_k.borrow().active_view != ActiveView::Editor
        {
            let view = st_k.borrow().active_view;
            if view == ActiveView::Section
                && dom::by_id("section-search-wrap")
                    .is_some_and(|el| el.class_list().contains("hidden"))
            {
                return;
            }
            let target_id = if view == ActiveView::Group {
                "group-search"
            } else {
                "search-items"
            };
            if let Some(inp) = dom::input_by_id(target_id) {
                ke.prevent_default();
                let _ = inp.focus();
                inp.select();
                return;
            }
        }

        if key == "Escape" {
            // 1. Dynamic confirm dialog
            if crate::ui::shell::close_confirm_dialog() {
                return;
            }
            // 2. Dropdown menus & context menu (return without closing editor!)
            let closed_dropdown = crate::ui::shell::close_all_dropdown_menus();
            let closed_ctx = crate::ui::shell::close_context_menu();
            if closed_dropdown || closed_ctx {
                ke.prevent_default();
                return;
            }
            // 3. Palette
            if st_k.borrow().palette_open {
                crate::ui::palette::close_palette(&st_k);
                return;
            }
            // 4. Reader
            if st_k.borrow().reader_open {
                crate::ui::reader::close_reader(&st_k);
                return;
            }
            // 5. STT modal
            if let Some(stt) = dom::by_id("stt-modal")
                && !stt.class_list().contains("hidden")
            {
                crate::ui::stt::close_stt_modal(&st_k);
                return;
            }
            // 6. Any other modal
            if crate::ui::modals::any_modal_open() {
                crate::ui::modals::close_all_modals(&st_k);
                return;
            }
            // 7. Selection mode
            if st_k.borrow().selection_mode {
                crate::ui::views::exit_selection_mode(&st_k);
                return;
            }
            // 8. Focus mode while editing (only when actually in Editor view)
            let (view, focus) = {
                let st = st_k.borrow();
                (st.active_view, st.settings.focus_mode)
            };
            if view == ActiveView::Editor
                && (focus || dom::body().class_list().contains("focus-mode"))
            {
                ke.prevent_default();
                if focus {
                    crate::ui::editor::toggle_focus_mode(&st_k);
                } else {
                    dom::toggle_body_class("focus-mode", false);
                }
                return;
            }
            // 9. Close editor
            if view == ActiveView::Editor {
                crate::ui::editor::close_item_editor(&st_k);
            }
        }
    });
}

/// Android PWA system Back (`popstate`) integration: peels off the topmost open UI layer
/// instead of exiting the PWA immediately.
pub fn setup_back_navigation(state: &SharedState) {
    let st_b = state.clone();
    dom::on_event(dom::window().as_ref(), "popstate", move |_| {
        if dom::body().class_list().contains("auth-locked") {
            if st_b.borrow().auth_add_mode {
                crate::ui::auth_view::close_auth_overlay();
            }
            return;
        }
        let closed = close_topmost_back_layer(&st_b);
        if closed && has_open_back_layer(&st_b) {
            dom::push_back_sentinel();
        }
    });
}

fn has_open_back_layer(state: &SharedState) -> bool {
    if dom::document()
        .query_selector(".confirm-overlay")
        .ok()
        .flatten()
        .is_some()
    {
        return true;
    }
    if dom::body().class_list().contains("sidebar-mobile-open") {
        return true;
    }
    if crate::ui::modals::any_modal_open() {
        return true;
    }
    let st = state.borrow();
    st.palette_open
        || st.reader_open
        || st.selection_mode
        || st.active_view == ActiveView::Editor
        || st.active_view == ActiveView::Group
}

fn close_topmost_back_layer(state: &SharedState) -> bool {
    if crate::ui::shell::close_confirm_dialog() {
        return true;
    }
    let closed_dd = crate::ui::shell::close_all_dropdown_menus();
    let closed_ctx = crate::ui::shell::close_context_menu();
    if closed_dd || closed_ctx {
        return true;
    }
    if state.borrow().palette_open {
        crate::ui::palette::close_palette(state);
        return true;
    }
    if state.borrow().reader_open {
        crate::ui::reader::close_reader(state);
        return true;
    }
    if let Some(stt) = dom::by_id("stt-modal")
        && !stt.class_list().contains("hidden")
    {
        crate::ui::stt::close_stt_modal(state);
        return true;
    }
    if crate::ui::modals::any_modal_open() {
        crate::ui::modals::close_all_modals(state);
        return true;
    }
    if dom::body().class_list().contains("sidebar-mobile-open") {
        crate::ui::shell::close_mobile_sidebar();
        return true;
    }
    if state.borrow().selection_mode {
        crate::ui::views::exit_selection_mode(state);
        return true;
    }
    let (view, focus, sec_id) = {
        let st = state.borrow();
        (
            st.active_view,
            st.settings.focus_mode,
            st.active_section_id.clone(),
        )
    };
    if view == ActiveView::Editor && (focus || dom::body().class_list().contains("focus-mode")) {
        if focus {
            crate::ui::editor::toggle_focus_mode(state);
        } else {
            dom::toggle_body_class("focus-mode", false);
        }
        return true;
    }
    if view == ActiveView::Editor {
        crate::ui::editor::close_item_editor(state);
        return true;
    }
    if view == ActiveView::Group
        && let Some(sid) = sec_id
    {
        crate::ui::views::open_section(state, &sid);
        return true;
    }
    false
}

/// Invokes V8 `--expose-gc` `window.gc()` when available (safe no-op on Web/PWA).
pub fn trigger_v8_gc() {
    if let Ok(val) = js_sys::Reflect::get(
        dom::window().as_ref(),
        &wasm_bindgen::JsValue::from_str("gc"),
    ) && let Ok(func) = val.dyn_into::<js_sys::Function>()
    {
        let _ = func.call0(&wasm_bindgen::JsValue::UNDEFINED);
    }
}

/// Aggressive WebView2 + Win32 working-set memory trimming policy for desktop (zero IPC flood & zero closure leaks).
pub fn setup_memory_saver(state: &SharedState) {
    if !state.borrow().is_desktop {
        return;
    }
    let idle_timer: Rc<RefCell<Option<i32>>> = Rc::new(RefCell::new(None));
    let is_low: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let last_reset_ms: Rc<Cell<f64>> = Rc::new(Cell::new(0.0));

    let st_idle = state.clone();
    let is_low_idle = is_low.clone();
    let timer_idle = idle_timer.clone();
    let idle_cb: Rc<Closure<dyn FnMut()>> = Rc::new(Closure::new(move || {
        *timer_idle.borrow_mut() = None;
        let busy = {
            let s = st_idle.borrow();
            s.stt_busy || s.stt_recording
        };
        if !busy && !is_low_idle.replace(true) {
            trigger_v8_gc();
            spawn_local(async {
                let _ = native_bridge::set_memory_level(true).await;
            });
        }
    }));

    let schedule_low = {
        let timer = idle_timer.clone();
        let cb = idle_cb.clone();
        move |delay_ms: i32| {
            if let Some(prev) = timer.borrow_mut().take() {
                dom::window().clear_timeout_with_handle(prev);
            }
            if let Ok(id) = dom::window().set_timeout_with_callback_and_timeout_and_arguments_0(
                (*cb).as_ref().unchecked_ref(),
                delay_ms,
            ) {
                *timer.borrow_mut() = Some(id);
            }
        }
    };

    // 4s post-boot active helper trim (only trims helper subprocesses; keeps renderer hot)
    let st_boot_trim = state.clone();
    let boot_trim_cb = Closure::once_into_js(move || {
        let busy = {
            let s = st_boot_trim.borrow();
            s.stt_busy || s.stt_recording
        };
        if !busy {
            spawn_local(async {
                let _ = native_bridge::trim_helper_processes().await;
            });
        }
    });
    let _ = dom::window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(boot_trim_cb.unchecked_ref(), 4_000);

    // Periodic 120s active helper trim while user is working
    let st_periodic = state.clone();
    let is_low_periodic = is_low.clone();
    let periodic_cb = Closure::<dyn FnMut()>::new(move || {
        let busy = {
            let s = st_periodic.borrow();
            s.stt_busy || s.stt_recording
        };
        if !busy && !is_low_periodic.get() {
            spawn_local(async {
                let _ = native_bridge::trim_helper_processes().await;
            });
        }
    });
    let _ = dom::window().set_interval_with_callback_and_timeout_and_arguments_0(
        periodic_cb.as_ref().unchecked_ref(),
        120_000,
    );
    periodic_cb.forget();

    // Initial idle trim timer (60s)
    schedule_low(60_000);

    // On user activity -> restore normal memory only if currently low; throttle timer resets to >= 2s
    for ev_name in [
        "mousemove",
        "mousedown",
        "keydown",
        "wheel",
        "touchstart",
        "focus",
    ] {
        let sl = schedule_low.clone();
        let is_low_ev = is_low.clone();
        let last_ev = last_reset_ms.clone();
        dom::on_event(dom::window().as_ref(), ev_name, move |_| {
            let was_low = is_low_ev.replace(false);
            if was_low {
                spawn_local(async {
                    let _ = native_bridge::set_memory_level(false).await;
                });
            }
            let now = now_ms() as f64;
            if was_low || (now - last_ev.get()) >= 2000.0 {
                last_ev.set(now);
                sl(60_000);
            }
        });
    }

    // Immediate trim on hide, 3s trim on blur
    let st_vis = state.clone();
    let is_low_vis = is_low.clone();
    dom::on_event(dom::document().as_ref(), "visibilitychange", move |_| {
        if dom::document().hidden()
            && !st_vis.borrow().stt_busy
            && !st_vis.borrow().stt_recording
            && !is_low_vis.replace(true)
        {
            trigger_v8_gc();
            spawn_local(async {
                let _ = native_bridge::set_memory_level(true).await;
            });
        }
    });
    let sl_blur = schedule_low;
    dom::on_event(dom::window().as_ref(), "blur", move |_| {
        sl_blur(15_000);
    });
}
