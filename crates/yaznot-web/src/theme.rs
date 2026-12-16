//! Theme CSS variables (Dark & warm-paper Light) + dynamic editor typography tokens.
//! Keeping theme tokens in Rust reduces static CSS byte size and ensures instant reactive switching.

use wasm_bindgen::{JsCast, JsValue};
use yaznot_core::models::{Settings, Theme};

use crate::dom;

const DARK_VARS: &[(&str, &str)] = &[
    ("--bg", "#111216"),
    ("--bg-deep", "#0c0d10"),
    ("--panel", "#17181d"),
    ("--panel-2", "#1c1e24"),
    ("--hover", "rgba(255, 255, 255, 0.045)"),
    ("--active", "rgba(255, 255, 255, 0.08)"),
    ("--line", "rgba(255, 255, 255, 0.075)"),
    ("--line-strong", "rgba(255, 255, 255, 0.14)"),
    ("--text", "#e8e6e1"),
    ("--text-strong", "#fbfaf7"),
    ("--muted", "#96938b"),
    ("--muted-2", "#7d7972"),
    ("--accent", "#ff7a3d"),
    ("--accent-hover", "#ff8d58"),
    ("--accent-soft", "rgba(255, 122, 61, 0.13)"),
    ("--accent-line", "rgba(255, 122, 61, 0.35)"),
    ("--accent-ink", "#1d0e06"),
    ("--green", "#68c69a"),
    ("--amber", "#dfb16a"),
    ("--red", "#e88a82"),
    ("--shadow-1", "0 1px 2px rgba(0, 0, 0, 0.3)"),
    ("--shadow-2", "0 18px 48px rgba(0, 0, 0, 0.5)"),
    ("--sheet", "#191a20"),
    ("--backdrop", "rgba(6, 6, 8, 0.62)"),
    ("--selection", "rgba(255, 122, 61, 0.24)"),
];

const LIGHT_VARS: &[(&str, &str)] = &[
    ("--bg", "#f7f5ef"),
    ("--bg-deep", "#efece3"),
    ("--panel", "#fffdf8"),
    ("--panel-2", "#f6f3eb"),
    ("--hover", "rgba(38, 30, 18, 0.04)"),
    ("--active", "rgba(38, 30, 18, 0.07)"),
    ("--line", "rgba(38, 30, 18, 0.095)"),
    ("--line-strong", "rgba(38, 30, 18, 0.17)"),
    ("--text", "#2e2a23"),
    ("--text-strong", "#16130f"),
    ("--muted", "#7d776c"),
    ("--muted-2", "#8c8579"),
    ("--accent", "#c9511a"),
    ("--accent-hover", "#b5440f"),
    ("--accent-soft", "rgba(201, 81, 26, 0.1)"),
    ("--accent-line", "rgba(201, 81, 26, 0.32)"),
    ("--accent-ink", "#fff8f3"),
    ("--green", "#2f8d5c"),
    ("--amber", "#9a6a1c"),
    ("--red", "#b3423a"),
    ("--shadow-1", "0 1px 2px rgba(60, 45, 25, 0.08)"),
    ("--shadow-2", "0 20px 50px rgba(60, 45, 25, 0.18)"),
    ("--sheet", "#fffdf8"),
    ("--backdrop", "rgba(40, 32, 20, 0.36)"),
    ("--selection", "rgba(226, 96, 31, 0.18)"),
];

pub fn apply_settings(s: &Settings) {
    let body = dom::body();
    let style = body.style();

    let is_light = s.theme == Theme::Light;
    dom::toggle_body_class("theme-light", is_light);
    let vars = if is_light { LIGHT_VARS } else { DARK_VARS };
    for &(k, v) in vars {
        let _ = style.set_property(k, v);
    }

    // Keep Android PWA status-bar / browser chrome color synced with active theme
    if let Ok(Some(meta)) = dom::document().query_selector("meta[name=\"theme-color\"]") {
        let _ = meta.set_attribute("content", if is_light { "#f7f5ef" } else { "#111216" });
    }

    let font_size = s.font_size.clamp(14, 24);
    let line_height = s.line_height.clamp(140, 220) as f64 / 100.0;
    let _ = style.set_property("--editor-font-size", &format!("{font_size}px"));
    let _ = style.set_property("--editor-line-height", &format!("{line_height:.2}"));
    let _ = style.set_property("--editor-width", &format!("{}px", s.editor_width.px()));

    dom::toggle_body_class("sidebar-collapsed", s.sidebar_hidden);
    dom::toggle_body_class("focus-mode", s.focus_mode);

    if let Some(ed) = dom::by_id("editor-content") {
        let _ = ed.set_attribute("spellcheck", if s.spellcheck { "true" } else { "false" });
    }
}

const MOBILE_CSS: &str = r#####":root{--app-vh:100dvh;--kb-offset:0px}.sidebar-backdrop{display:none;position:fixed;inset:0;background:rgba(4,4,6,0.58);-webkit-backdrop-filter:blur(2px);backdrop-filter:blur(2px);z-index:99;opacity:0;transition:opacity 0.24s cubic-bezier(0.22,1,0.36,1)}body.sidebar-mobile-open .sidebar-backdrop{display:block;opacity:1}#sidebar.dragging{transition:none!important;will-change:transform}#sidebar-backdrop.dragging{display:block;transition:none!important;will-change:opacity}button.sidebar-sync{width:100%;background:transparent;border:1px solid transparent;border-radius:8px;text-align:left;cursor:pointer;transition:background var(--dur) var(--ease),border-color var(--dur) var(--ease)}button.sidebar-sync:hover{background:var(--hover)}button.sidebar-sync:active{background:var(--active)}.offline-banner{display:flex;align-items:center;gap:8px;margin:0 0 12px;padding:8px 12px;border-radius:10px;background:color-mix(in srgb,var(--amber) 14%,var(--panel));border:1px solid color-mix(in srgb,var(--amber) 38%,transparent);color:var(--text-strong);font-size:12px;font-weight:550;line-height:1.4}.offline-dot{width:7px;height:7px;border-radius:50%;background:var(--amber);flex-shrink:0}.pwa-install-card{margin-top:14px;padding:12px 13px;background:var(--bg);border:1px solid var(--accent-line);border-radius:11px;display:flex;flex-direction:column;gap:6px}.pwa-install-card-head{font-size:12.5px;font-weight:650;color:var(--text-strong)}.pwa-install-card-desc{font-size:11.5px;line-height:1.55;color:var(--muted)}.pwa-install-btn{display:inline-flex;align-items:center;justify-content:center;gap:7px;min-height:38px;padding:7px 12px;border-radius:9px;border:1px solid var(--accent-line);background:var(--accent-soft);color:var(--accent);font-size:12px;font-weight:650;cursor:pointer;width:100%}button,.nav-btn,.item,.book-card,.account-row,.restore-mode,.menu-item,.toolbar-btn,.auth-btn,.auth-lang button,.icon-btn,.sidebar-sync,.pwa-install-btn{touch-action:manipulation;-webkit-tap-highlight-color:transparent}.nav-btn,.group-card,.book-card,.item,.icon-btn,.toolbar-btn,.menu-item,.sidebar,.editor-toolbar,.view-header,.editor-header,.sidebar-sync,.pwa-install-btn,.btn-primary,.btn-secondary,.btn-back,.btn-new{-webkit-touch-callout:none;-webkit-user-select:none;user-select:none}@media (max-width:768px),(pointer:coarse){input[type="text"],input[type="email"],input[type="search"],input[type="url"],input[type="password"],input:not([type]),textarea,select{font-size:max(16px,1rem)}}@media (hover:none){.item-delete,.book-card-delete{opacity:1}.item-delete{width:44px;height:44px;font-size:20px}.book-card-delete{width:44px;height:44px;font-size:20px}.nav-btn:hover,.item:hover,.book-card:hover,.item-delete:hover,.book-card-delete:hover{background:transparent}.item:hover{border-color:transparent}.item:hover+.item{border-top-color:var(--line)}.book-card:hover{transform:none;box-shadow:none}.item-delete:hover,.book-card-delete:hover{color:var(--muted-2)}}@media (max-width:768px),(max-height:520px) and (orientation:landscape){body{font-size:14.5px}.app{height:100vh;height:var(--app-vh,100dvh)}.main-content{padding:0 calc(16px + var(--safe-right)) calc(28px + var(--safe-bottom)) calc(16px + var(--safe-left));-webkit-overflow-scrolling:touch;overscroll-behavior-y:contain;scroll-behavior:auto!important;scroll-padding-top:calc(104px + var(--safe-top));scroll-padding-bottom:calc(24px + var(--safe-bottom))}.offline-banner{margin-top:calc(10px + var(--safe-top));margin-bottom:4px}.view-header{flex-wrap:wrap;align-items:center;padding-top:calc(12px + var(--safe-top));padding-bottom:11px;margin-bottom:14px;gap:9px}.view-header .header-left{padding-left:52px;gap:9px;min-width:0;flex:1}.view-title,.section-icon-display{font-size:21px}.view-sub{font-size:10.5px}.header-actions{gap:5px}.btn-new{padding:10px 14px;min-height:44px;font-size:12.5px}.btn-more{width:44px;height:44px}.sidebar-reveal{display:flex!important;top:calc(8px + var(--safe-top));left:calc(10px + var(--safe-left));width:44px;height:44px;background:color-mix(in srgb,var(--panel) 90%,transparent);border:1px solid var(--line-strong);z-index:50}body.editing .sidebar-reveal,body.sidebar-mobile-open .sidebar-reveal{display:none!important}.sidebar{position:fixed;top:0;bottom:0;left:0;height:var(--app-vh,100dvh);width:84vw;max-width:320px;z-index:100;transform:translateX(-100%);transition:transform 0.28s cubic-bezier(0.22,1,0.36,1);display:flex!important;padding:calc(14px + var(--safe-top)) 12px calc(12px + var(--safe-bottom)) calc(12px + var(--safe-left));box-shadow:12px 0 40px rgba(0,0,0,0.28)}body.sidebar-mobile-open .sidebar{transform:translateX(0)}body.sidebar-dragging .sidebar{transition:none!important;will-change:transform}body.sidebar-dragging .sidebar-backdrop{display:block;transition:none!important;will-change:opacity}.sidebar-head{padding-bottom:10px}.brand-name{font-size:17px}.sidebar-collapse-btn{display:none}.sidebar-account-top{min-height:44px}.sidebar-sync{min-height:38px;padding:6px 8px}.sidebar-tool,.sidebar-head-actions .icon-btn,.icon-btn{min-width:44px;min-height:44px}.nav-btn,.nav-new-section{min-height:44px}.search-wrap{margin-bottom:13px;max-width:100%}.search-input{min-height:44px;border-radius:10px}.item{padding:12px}.item-title{font-size:14.5px}.item-preview{font-size:11.5px}.grid-container{grid-template-columns:repeat(auto-fill,minmax(148px,1fr));gap:11px}.book-card{min-height:112px;padding:14px 44px 13px 14px}.book-card.selectable{padding-left:44px}.book-card-title{font-size:14px}.empty-state{padding:48px 16px}.editor-sticky{z-index:12}.editor-header{margin:0 calc(-16px - var(--safe-right)) 0 calc(-16px - var(--safe-left));padding:calc(8px + var(--safe-top)) calc(16px + var(--safe-right)) 8px calc(16px + var(--safe-left));gap:6px}.editor-title{font-size:16px;max-width:44vw}.editor-meta{gap:5px;font-size:10px;margin-top:0}.editor-meta #editor-read-time,.editor-meta .meta-sep{display:none}.editor-actions{gap:2px}.editor-actions .icon-btn{width:44px;height:44px}.editor-body{max-width:100%}body.editor-compact .editor-meta,body.editor-compact .editor-actions{display:none}body.editor-compact .editor-header{padding-bottom:7px;margin-bottom:0}.editor-toolbar{flex-wrap:nowrap;overflow-x:auto;overflow-y:hidden;touch-action:pan-x;padding:6px 0 8px;margin-bottom:0;-webkit-overflow-scrolling:touch;scrollbar-width:none;-webkit-mask-image:linear-gradient(to right,#000 calc(100% - 22px),transparent 100%);mask-image:linear-gradient(to right,#000 calc(100% - 22px),transparent 100%)}.editor-toolbar::-webkit-scrollbar,.guide-toc::-webkit-scrollbar{display:none}.toolbar-group{flex:0 0 auto}.toolbar-sep{flex:0 0 1px;margin:0 4px}.toolbar-btn{min-width:44px;height:44px;padding:0 10px;font-size:14px;flex:0 0 auto}.toolbar-btn .icon{width:17px;height:17px}.editor-content{font-size:var(--editor-font-size,17px);line-height:var(--editor-line-height,1.85);min-height:50vh;padding:16px 0 calc(96px + var(--safe-bottom)) 0}body.kb-open .guide-fab{display:none!important}body.editing .main-content,body.kb-open .main-content{scroll-behavior:auto!important}body.focus-mode.editing .editor-body{max-width:100%;padding:calc(54px + var(--safe-top)) calc(18px + var(--safe-right)) 0 calc(18px + var(--safe-left))}body.focus-mode.editing .editor-content{min-height:calc(var(--app-vh,100dvh) - 54px - var(--safe-top));padding:0 0 calc(72px + var(--safe-bottom))}body.focus-mode.editing .focus-exit{top:calc(8px + var(--safe-top));right:calc(10px + var(--safe-right));width:44px;height:44px;opacity:0.6}body.focus-mode.editing .focus-exit .icon{width:18px;height:18px}.reader{display:flex;left:0;height:var(--app-vh,100dvh)}.reader::before{content:'';position:absolute;top:0;left:0;right:0;height:var(--safe-top);background:var(--bg);z-index:55;pointer-events:none}.reader-body{height:100%;-webkit-overflow-scrolling:touch;overscroll-behavior-y:contain}.reader-topbar{position:absolute;top:0;left:0;right:0;z-index:56;padding:calc(8px + var(--safe-top)) calc(12px + var(--safe-right)) 8px calc(12px + var(--safe-left));background:color-mix(in srgb,var(--bg-deep) 94%,transparent);-webkit-backdrop-filter:blur(12px);backdrop-filter:blur(12px)}.reader.reader-bar-hidden .reader-topbar{transform:translateY(-110%);opacity:0;pointer-events:none}.reader-book-title{font-size:12.5px;max-width:62vw}.reader-progress{font-size:11px}.reader-progress-bar{top:var(--safe-top)}.reader-content{max-width:100%;padding:calc(58px + var(--safe-top)) calc(18px + var(--safe-right)) calc(72px + var(--safe-bottom)) calc(18px + var(--safe-left))}.reader-chapter{margin-bottom:48px}.reader-chapter:not(:last-child){padding-bottom:34px}.reader-chapter-title{font-size:21px;margin-bottom:18px}.reader-chapter-content{font-size:16px;line-height:1.85}.modal-overlay,.guide-overlay{align-items:flex-end;padding:0 0 var(--kb-offset,0px)}.modal,.modal-section,.modal-settings,.modal-stats,.modal-trash,.modal-move,.modal-share,.modal-shares,.modal-import,.modal-restore,.modal-stt{width:100%!important;max-width:100%!important;border-radius:18px 18px 0 0;max-height:calc(var(--app-vh,100dvh) - 16px - var(--safe-top));overflow-y:auto;-webkit-overflow-scrolling:touch;padding:18px calc(16px + var(--safe-right)) calc(16px + var(--safe-bottom)) calc(16px + var(--safe-left));border-left:0;border-right:0;border-bottom:0;animation:sheetUp 0.22s var(--ease)}@keyframes sheetUp{from{transform:translateY(16px);opacity:0.5}to{transform:translateY(0);opacity:1}}.modal-actions{position:sticky;bottom:0;background:inherit;padding:10px 0 2px;margin-top:14px}.modal-actions .btn-primary,.modal-actions .btn-secondary{flex:1;min-height:44px}.modal-title{font-size:16px}.shares-list,.trash-list{max-height:48vh;max-height:48dvh}.import-preview{max-height:34vh;max-height:34dvh}.auth-overlay{height:var(--app-vh,100dvh);padding:calc(18px + var(--safe-top)) calc(14px + var(--safe-right)) calc(18px + var(--safe-bottom) + var(--kb-offset,0px)) calc(14px + var(--safe-left));overflow-y:auto;-webkit-overflow-scrolling:touch;align-items:safe center}.auth-card{margin:auto}.auth-btn{min-height:44px}.auth-lang button{min-width:52px;min-height:44px;font-size:12.5px}.auth-cancel{width:44px;height:44px;font-size:15px}.account-menu{max-height:55vh;max-height:55dvh}.account-row{min-height:46px;padding:9px 8px}.account-menu-item{min-height:44px}.palette-overlay{height:var(--app-vh,100dvh);padding:calc(10px + var(--safe-top)) 12px calc(12px + var(--kb-offset,0px))}.palette{max-height:calc(var(--app-vh,100dvh) - 24px - var(--safe-top))}.palette-results{max-height:56vh;max-height:56dvh}.toast-container{bottom:calc(16px + var(--safe-bottom) + var(--kb-offset,0px));width:calc(100% - 24px)}.toast{width:100%;justify-content:space-between}.bulk-bar{bottom:calc(12px + var(--safe-bottom));width:calc(100% - 20px);padding:8px;gap:6px}.bulk-count{width:100%;text-align:center}.bulk-btn{flex:1;text-align:center;min-height:44px}body.bulk-active .toast-container{bottom:calc(104px + var(--safe-bottom))}body.bulk-active .guide-fab{display:none}.btn-primary,.btn-secondary,.btn-back,.editor-action-btn,.sidebar-footer-btn,.sidebar-footer-icon,.trash-restore,.shares-tab,.structure-option,.type-option,.pwa-install-btn{min-height:44px}.btn-back{min-width:44px;min-height:44px}.menu-item{min-height:44px;font-size:13.5px}.search-input,.modal-input,.modal-textarea,.auth-input,.palette-input,.modal-select,.stt-result{font-size:16px}#auth-code{font-size:20px;letter-spacing:4px}.guide-sheet{width:100%;height:calc(var(--app-vh,100dvh) - 8px);max-height:calc(var(--app-vh,100dvh) - 8px);border-radius:18px 18px 0 0;border-left:0;border-right:0;border-bottom:0;animation:sheetUp 0.24s var(--ease)}.guide-head{padding:calc(12px + var(--safe-top)) 14px 12px}.guide-title{font-size:15px}.guide-sub{font-size:10.5px}.guide-welcome{margin:10px 14px 0;font-size:11.5px}.guide-layout{flex-direction:column;min-height:0}.guide-toc{width:100%;flex-shrink:0;display:flex;gap:5px;overflow-x:auto;overflow-y:hidden;padding:9px 14px;border-right:none;border-bottom:1px solid var(--line);-webkit-overflow-scrolling:touch;scrollbar-width:none}.guide-toc-btn{flex:0 0 auto;width:auto;margin-bottom:0;padding:8px 12px;min-height:40px;border:1px solid var(--line);border-radius:999px;font-size:11.5px;white-space:nowrap}.guide-toc-btn.active{border-color:var(--accent-line)}.guide-body{padding:4px 16px calc(24px + var(--safe-bottom));scroll-behavior:auto}.guide-section h2{font-size:17px}.guide-section p,.guide-section li{font-size:13.5px;line-height:1.72}.guide-section table{display:block;overflow-x:auto;font-size:12px}.guide-foot{padding:10px 14px calc(10px + var(--safe-bottom));gap:8px}.guide-foot-note{display:none}.guide-foot-actions{width:100%}.guide-foot-actions .btn-primary,.guide-foot-actions .btn-secondary{flex:1;min-height:44px}.guide-fab{right:calc(14px + var(--safe-right));bottom:calc(14px + var(--safe-bottom));width:44px;height:44px;opacity:0.6}.stt-model-pill{display:none}.stt-record-zone{padding:11px;gap:10px}.stt-record-btn{padding:12px 14px;min-height:44px;font-size:13.5px}.stt-record-side{width:88px}.stt-timer{font-size:17px}.stt-toolbar-row{flex-wrap:wrap}.stt-lang{width:100%}.stt-lang-btn{flex:1;padding:10px 4px;min-height:44px}.stt-actions .btn-primary,.stt-actions .btn-secondary{flex:1;padding:10px 12px;min-height:44px}.stt-result{min-height:100px}body:has(.modal-overlay:not(.hidden)) .toast-container{top:calc(12px + var(--safe-top));bottom:auto}body.view-group .sidebar-reveal{display:none!important}body.view-group .view-header .header-left{padding-left:0}}@media (max-width:480px),(max-height:520px) and (orientation:landscape){.btn-new{width:44px;min-height:44px;padding:0}.btn-new span{display:none}.editor-title{max-width:42vw}}@media (max-height:520px) and (orientation:landscape){.view-header{padding-top:calc(8px + var(--safe-top))}.sidebar-reveal{top:calc(6px + var(--safe-top))}.guide-sheet{height:94dvh}.editor-content{padding-bottom:26vh}}"#####;

pub fn inject_mobile_css() {
    let doc = dom::document();
    if doc.get_element_by_id("yaznot-mobile-css").is_some() {
        return;
    }
    if let Ok(Some(head)) = doc.query_selector("head")
        && let Ok(st) = doc.create_element("style")
    {
        let _ = st.set_attribute("id", "yaznot-mobile-css");
        st.set_text_content(Some(MOBILE_CSS));
        let _ = head.append_child(&st);
    }
}

/// Sync `:root` `--app-vh`, `--kb-offset`, and `body.kb-open` with `window.visualViewport`
/// so iOS Safari / Standalone PWA (which ignores `interactive-widget=resizes-content`) keeps
/// the editor toolbar, auth card, and bottom-sheet modals cleanly above the soft keyboard.
pub fn setup_visual_viewport() {
    let last_vh = std::rc::Rc::new(std::cell::Cell::new(-1.0_f64));
    let last_kb = std::rc::Rc::new(std::cell::Cell::new(-1.0_f64));
    let apply = move || {
        let win = dom::window();
        let inner_h = win
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .filter(|h| h.is_finite() && *h > 0.0)
            .unwrap_or(0.0);

        let vv = js_sys::Reflect::get(win.as_ref(), &JsValue::from_str("visualViewport")).ok();
        let (vh, kb_offset) = if let Some(ref vv_val) = vv
            && !vv_val.is_null()
            && !vv_val.is_undefined()
        {
            let vv_h = js_sys::Reflect::get(vv_val, &JsValue::from_str("height"))
                .ok()
                .and_then(|v| v.as_f64())
                .filter(|h| h.is_finite() && *h > 0.0)
                .unwrap_or(inner_h);
            let vv_top = js_sys::Reflect::get(vv_val, &JsValue::from_str("offsetTop"))
                .ok()
                .and_then(|v| v.as_f64())
                .filter(|t| t.is_finite() && *t >= 0.0)
                .unwrap_or(0.0);
            let offset = if inner_h > 0.0 {
                (inner_h - vv_h - vv_top).max(0.0).round()
            } else {
                0.0
            };
            (vv_h.round(), offset)
        } else {
            (inner_h.round(), 0.0)
        };

        let vh_changed = vh > 0.0 && (last_vh.get() < 0.0 || (vh - last_vh.get()).abs() >= 2.0);
        let kb_changed = last_kb.get() < 0.0 || (kb_offset - last_kb.get()).abs() >= 2.0;
        if !vh_changed && !kb_changed {
            return;
        }

        if let Some(root) = dom::document()
            .document_element()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let st = root.style();
            if vh_changed {
                last_vh.set(vh);
                let _ = st.set_property("--app-vh", &format!("{vh}px"));
            }
            if kb_changed {
                last_kb.set(kb_offset);
                let _ = st.set_property("--kb-offset", &format!("{kb_offset}px"));
            }
        }
        if kb_changed {
            dom::toggle_body_class("kb-open", kb_offset > 100.0);
        }
    };

    apply();

    let win = dom::window();
    if let Ok(vv_val) = js_sys::Reflect::get(win.as_ref(), &JsValue::from_str("visualViewport"))
        && let Ok(vv_target) = vv_val.dyn_into::<web_sys::EventTarget>()
    {
        let a1 = apply.clone();
        dom::on_event(&vv_target, "resize", move |_| a1());
        let a2 = apply.clone();
        dom::on_event(&vv_target, "scroll", move |_| a2());
    }
    let a3 = apply.clone();
    dom::on_event(win.as_ref(), "resize", move |_| a3());
    dom::on_event(win.as_ref(), "orientationchange", move |_| apply());
}

#[cfg(test)]
mod tests {
    use super::MOBILE_CSS;

    #[test]
    fn mobile_css_has_valid_calc_spacing() {
        let mut rest = MOBILE_CSS;
        while let Some(idx) = rest.find("calc(") {
            let after = &rest[idx + 5..];
            let bytes = after.as_bytes();
            for (i, &b) in bytes.iter().enumerate() {
                if b == b'+' {
                    assert!(
                        i > 0
                            && bytes[i - 1] == b' '
                            && i + 1 < bytes.len()
                            && bytes[i + 1] == b' ',
                        "invalid calc(+) spacing near: {}",
                        &after[..after.len().min(48)]
                    );
                }
            }
            rest = after;
        }
    }
}
