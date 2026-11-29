//! Zero-framework direct-DOM helpers and leak-free event registry.

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, Element, Event, HtmlElement, HtmlInputElement, HtmlTextAreaElement, Window};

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
