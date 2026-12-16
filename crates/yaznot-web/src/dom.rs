//! Zero-framework direct-DOM helpers and leak-free event registry.

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Document, Element, Event, HtmlElement, HtmlInputElement, HtmlTextAreaElement, Window,
};

pub fn window() -> Window {
    web_sys::window().expect("global window")
}

pub fn document() -> Document {
    window().document().expect("document")
}

pub fn body() -> HtmlElement {
    document().body().expect("body")
}

pub fn by_id(id: &str) -> Option<Element> {
    document().get_element_by_id(id)
}

pub fn html_by_id(id: &str) -> Option<HtmlElement> {
    by_id(id).and_then(|e| e.dyn_into().ok())
}

pub fn input_by_id(id: &str) -> Option<HtmlInputElement> {
    by_id(id).and_then(|e| e.dyn_into().ok())
}

pub fn textarea_by_id(id: &str) -> Option<HtmlTextAreaElement> {
    by_id(id).and_then(|e| e.dyn_into().ok())
}

pub fn set_text(id: &str, text: &str) {
    if let Some(el) = by_id(id) {
        el.set_text_content(Some(text));
    }
}

pub fn set_html(id: &str, html: &str) {
    if let Some(el) = by_id(id) {
        el.set_inner_html(html);
    }
}

pub fn set_hidden(id: &str, hidden: bool) {
    if let Some(el) = by_id(id) {
        let _ = if hidden {
            el.class_list().add_1("hidden")
        } else {
            el.class_list().remove_1("hidden")
        };
    }
}

pub fn toggle_body_class(cls: &str, on: bool) {
    let cl = body().class_list();
    let _ = if on { cl.add_1(cls) } else { cl.remove_1(cls) };
}

pub fn create_el(tag: &str, class_name: &str) -> Element {
    let el = document().create_element(tag).expect("create_element");
    if !class_name.is_empty() {
        el.set_class_name(class_name);
    }
    el
}

pub fn on_event<F>(target: &web_sys::EventTarget, event_name: &str, mut handler: F)
where
    F: FnMut(Event) + 'static,
{
    let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| handler(e));
    let _ = target.add_event_listener_with_callback(event_name, cb.as_ref().unchecked_ref());
    cb.forget();
}

pub fn on_event_with_passive<F>(
    target: &web_sys::EventTarget,
    event_name: &str,
    passive: bool,
    mut handler: F,
) where
    F: FnMut(Event) + 'static,
{
    let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| handler(e));
    let opts = web_sys::AddEventListenerOptions::new();
    opts.set_passive(passive);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        event_name,
        cb.as_ref().unchecked_ref(),
        &opts,
    );
    cb.forget();
}

pub fn is_mobile_viewport() -> bool {
    window()
        .match_media("(max-width: 768px), (max-height: 520px) and (orientation: landscape)")
        .ok()
        .flatten()
        .map(|m| m.matches())
        .unwrap_or(false)
}

pub fn is_standalone_pwa() -> bool {
    let media_standalone = window()
        .match_media("(display-mode: standalone)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches());
    if media_standalone {
        return true;
    }
    js_sys::Reflect::get(
        window().navigator().as_ref(),
        &wasm_bindgen::JsValue::from_str("standalone"),
    )
    .ok()
    .and_then(|v| v.as_bool())
    .unwrap_or(false)
}

pub fn is_ios_safari() -> bool {
    let nav = window().navigator();
    let ua = nav.user_agent().unwrap_or_default().to_ascii_lowercase();
    let is_ios_ua = ua.contains("iphone") || ua.contains("ipad") || ua.contains("ipod");
    let is_ipad_os = ua.contains("macintosh")
        && js_sys::Reflect::get(
            nav.as_ref(),
            &wasm_bindgen::JsValue::from_str("maxTouchPoints"),
        )
        .ok()
        .and_then(|v| v.as_f64())
        .is_some_and(|n| n > 1.0);
    if !is_ios_ua && !is_ipad_os {
        return false;
    }
    ua.contains("safari")
        && !ua.contains("crios")
        && !ua.contains("fxios")
        && !ua.contains("edgios")
        && !ua.contains("opios")
}

pub fn supports_web_share() -> bool {
    js_sys::Reflect::get(
        window().navigator().as_ref(),
        &wasm_bindgen::JsValue::from_str("share"),
    )
    .ok()
    .is_some_and(|v| v.is_function())
}

pub fn on_click_id<F>(id: &str, handler: F)
where
    F: FnMut(Event) + 'static,
{
    if let Some(el) = by_id(id) {
        on_event(el.as_ref(), "click", handler);
    }
}

pub fn set_attr(id: &str, attr: &str, val: &str) {
    if let Some(el) = by_id(id) {
        let _ = el.set_attribute(attr, val);
    }
}

pub fn focus_id(id: &str) {
    if let Some(el) = html_by_id(id) {
        let _ = el.focus();
    }
}

/// Find the nearest ancestor (or self) matching `selector` starting from an event's target.
pub fn event_closest(e: &Event, selector: &str) -> Option<Element> {
    let target = e.target()?;
    let el = if let Ok(el) = target.clone().dyn_into::<Element>() {
        el
    } else if let Ok(node) = target.dyn_into::<web_sys::Node>() {
        node.parent_element()?
    } else {
        return None;
    };
    el.closest(selector).ok().flatten()
}

/// Push a single lightweight History API sentinel so Android's system Back button/gesture
/// closes the topmost modal/reader/editor/drawer instead of immediately exiting the PWA.
pub fn push_back_sentinel() {
    let Ok(history) = window().history() else {
        return;
    };
    let already = history
        .state()
        .ok()
        .and_then(|v| v.as_string())
        .is_some_and(|s| s == "yaznot-layer");
    if !already {
        let _ =
            history.push_state_with_url(&wasm_bindgen::JsValue::from_str("yaznot-layer"), "", None);
    }
}
