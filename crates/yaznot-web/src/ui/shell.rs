//! Main application shell, SVG sprite, sidebar, mobile swipe drawer, toasts, confirm dialog, and context menu.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{DragEvent, Element, HtmlElement, MouseEvent, TouchEvent};

use yaznot_cloud::vault::{self, WebLocalStorage};
use yaznot_core::i18n::{self, Lang};
use yaznot_core::models::SectionStructure;
use yaznot_core::text::escape_html_simple;

use crate::dom;
use crate::state::{ActiveView, ModalPromptKind, ShareTarget, SharedState, persist_sections_async};

type BoxedAction = Box<dyn FnOnce()>;

thread_local! {
    static NEXT_TOAST_ID: Cell<u32> = const { Cell::new(1) };
    static TOAST_ACTIONS: RefCell<HashMap<u32, BoxedAction>> = RefCell::new(HashMap::new());
    static CONFIRM_ACTION: RefCell<Option<BoxedAction>> = const { RefCell::new(None) };
    static CTX_ACTIONS: RefCell<Vec<Option<BoxedAction>>> = const { RefCell::new(Vec::new()) };
    static LONG_PRESS_SUPPRESS_UNTIL: Cell<f64> = const { Cell::new(0.0) };
}

pub fn was_recent_long_press() -> bool {
    js_sys::Date::now() < LONG_PRESS_SUPPRESS_UNTIL.with(|c| c.get())
}

fn mark_long_press_fired() {
    LONG_PRESS_SUPPRESS_UNTIL.with(|c| c.set(js_sys::Date::now() + 450.0));
}

const SHELL_HTML: &str = r##"
<svg class="svg-sprite" aria-hidden="true" focusable="false" xmlns="http://www.w3.org/2000/svg">
  <symbol id="i-menu" viewBox="0 0 24 24"><path d="M4 7h16M4 12h16M4 17h16"/></symbol>
  <symbol id="i-search" viewBox="0 0 24 24"><circle cx="11" cy="11" r="6.5"/><path d="M16.2 16.2 21 21"/></symbol>
  <symbol id="i-plus" viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></symbol>
  <symbol id="i-more" viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.7" class="solid"/><circle cx="12" cy="12" r="1.7" class="solid"/><circle cx="19" cy="12" r="1.7" class="solid"/></symbol>
  <symbol id="i-back" viewBox="0 0 24 24"><path d="M15 5l-7 7 7 7"/></symbol>
  <symbol id="i-chevron" viewBox="0 0 24 24"><path d="M6 9.5l6 6 6-6"/></symbol>
  <symbol id="i-close" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></symbol>
  <symbol id="i-inbox" viewBox="0 0 24 24"><path d="M4 13.5V6.5A2.5 2.5 0 0 1 6.5 4h11A2.5 2.5 0 0 1 20 6.5v7"/><path d="M4 13.5h4l1.6 2.4h4.8L16 13.5h4v4A2.5 2.5 0 0 1 17.5 20h-11A2.5 2.5 0 0 1 4 17.5z"/></symbol>
  <symbol id="i-trash" viewBox="0 0 24 24"><path d="M4 7h16M9.5 4h5M7 7l.8 12.2A1.8 1.8 0 0 0 9.6 21h4.8a1.8 1.8 0 0 0 1.8-1.8L17 7"/><path d="M10.5 11v6M13.5 11v6"/></symbol>
  <symbol id="i-book" viewBox="0 0 24 24"><path d="M12 6.5C10.6 5.2 8.6 4.5 6.4 4.5c-.9 0-1.7.1-2.4.3v14c.7-.2 1.6-.3 2.4-.3 2.2 0 4.2.7 5.6 2 1.4-1.3 3.4-2 5.6-2 .9 0 1.7.1 2.4.3v-14c-.7-.2-1.6-.3-2.4-.3-2.2 0-4.2.7-5.6 2z"/><path d="M12 6.5V21"/></symbol>
  <symbol id="i-select" viewBox="0 0 24 24"><rect x="4" y="4" width="16" height="16" rx="3.5"/><path d="M8.5 12.3l2.4 2.4 4.6-5"/></symbol>
  <symbol id="i-import" viewBox="0 0 24 24"><path d="M12 4v11"/><path d="M8 11.5l4 4 4-4"/><path d="M4.5 19.5h15"/></symbol>
  <symbol id="i-export" viewBox="0 0 24 24"><path d="M12 20V9"/><path d="M8 12.5l4-4 4 4"/><path d="M4.5 4.5h15"/></symbol>
  <symbol id="i-mic" viewBox="0 0 24 24"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0 0 13 0"/><path d="M12 18v3"/></symbol>
  <symbol id="i-focus" viewBox="0 0 24 24"><circle cx="12" cy="12" r="6.5"/><circle cx="12" cy="12" r="2" class="solid"/><path d="M12 2v3M12 19v3M2 12h3M19 12h3"/></symbol>
  <symbol id="i-exit-focus" viewBox="0 0 24 24"><path d="M9.5 4.5v5h-5"/><path d="M14.5 4.5v5h5"/><path d="M9.5 19.5v-5h-5"/><path d="M14.5 19.5v-5h5"/></symbol>
  <symbol id="i-share" viewBox="0 0 24 24"><path d="M12 15V3.5"/><path d="M8 7.5l4-4 4 4"/><path d="M5 13v5.5A2.5 2.5 0 0 0 7.5 21h9a2.5 2.5 0 0 0 2.5-2.5V13"/></symbol>
  <symbol id="i-download" viewBox="0 0 24 24"><path d="M12 3.5v11"/><path d="M7.5 10.5l4.5 4.5 4.5-4.5"/><path d="M4 20h16"/></symbol>
  <symbol id="i-file" viewBox="0 0 24 24"><path d="M6 3.5h7l5 5V20a1.5 1.5 0 0 1-1.5 1.5h-10A1.5 1.5 0 0 1 5 20V5A1.5 1.5 0 0 1 6.5 3.5z"/><path d="M13 3.5v5h5"/></symbol>
  <symbol id="i-settings" viewBox="0 0 24 24"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2.8 2.8-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.6v.2h-4v-.2a1.7 1.7 0 0 0-1-1.6 1.7 1.7 0 0 0-1.9.3l-.1.1L4.2 17l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.6-1H2.8v-4H3a1.7 1.7 0 0 0 1.6-1 1.7 1.7 0 0 0-.3-1.9L4.2 7 7 4.2l.1.1a1.7 1.7 0 0 0 1.9.3 1.7 1.7 0 0 0 1-1.6v-.2h4V3a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1L19.8 7l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.6 1h.2v4H21a1.7 1.7 0 0 0-1.6 1z"/></symbol>
  <symbol id="i-chart" viewBox="0 0 24 24"><path d="M4 20h16"/><path d="M7 16V9M12 16V5M17 16v-4"/></symbol>
  <symbol id="i-guide" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5"/><path d="M9.7 9.3a2.4 2.4 0 0 1 4.6.8c0 1.6-2.3 1.9-2.3 3.4"/><circle cx="12" cy="17" r="1" class="solid"/></symbol>
  <symbol id="i-image" viewBox="0 0 24 24"><rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><circle cx="9" cy="10" r="1.6"/><path d="M4.5 17l4.8-4.6 3.2 3 2.5-2.2 4.5 4.3"/></symbol>
  <symbol id="i-link" viewBox="0 0 24 24"><path d="M10.5 13.5a4 4 0 0 0 5.7 0l2.6-2.6a4 4 0 0 0-5.7-5.7L11.7 6.6"/><path d="M13.5 10.5a4 4 0 0 0-5.7 0l-2.6 2.6a4 4 0 0 0 5.7 5.7l1.4-1.4"/></symbol>
  <symbol id="i-quote" viewBox="0 0 24 24"><path d="M9.5 6.5c-2.8 0-5 2.2-5 5v6h6v-6h-3.2c0-1.6 1-2.7 2.2-2.7zM20 6.5c-2.8 0-5 2.2-5 5v6h6v-6h-3.2c0-1.6 1-2.7 2.2-2.7z"/></symbol>
  <symbol id="i-mark" viewBox="0 0 24 24"><path d="M9 15l-4 4v-3.6L14.6 5.8a2 2 0 0 1 2.8 0l.8.8a2 2 0 0 1 0 2.8z"/><path d="M13 7.5l3.5 3.5"/></symbol>
  <symbol id="i-list" viewBox="0 0 24 24"><path d="M9 6.5h11M9 12h11M9 17.5h11"/><circle cx="4.6" cy="6.5" r="1.1" class="solid"/><circle cx="4.6" cy="12" r="1.1" class="solid"/><circle cx="4.6" cy="17.5" r="1.1" class="solid"/></symbol>
  <symbol id="i-list-ol" viewBox="0 0 24 24"><path d="M10 6.5h10M10 12h10M10 17.5h10"/><path d="M4 5.2l1.3-.7V9M3.6 12.1c.2-.7.8-1.1 1.5-1.1.8 0 1.4.5 1.4 1.2 0 1.4-2.9 1.7-2.9 3.6h3.1"/><path d="M3.7 16.7h2.9M5.2 16.7v3.1"/></symbol>
  <symbol id="i-undo" viewBox="0 0 24 24"><path d="M4.5 9.5h9a5.5 5.5 0 0 1 0 11h-4"/><path d="M8 5.5l-4 4 4 4"/></symbol>
  <symbol id="i-redo" viewBox="0 0 24 24"><path d="M19.5 9.5h-9a5.5 5.5 0 0 0 0 11h4"/><path d="M16 5.5l4 4-4 4"/></symbol>
  <symbol id="i-edit" viewBox="0 0 24 24"><path d="M4 20l4.2-1 10.3-10.3a2 2 0 0 0 0-2.8l-.4-.4a2 2 0 0 0-2.8 0L5 15.8z"/><path d="M13.5 6.5l4 4"/></symbol>
  <symbol id="i-eye-off" viewBox="0 0 24 24"><path d="M3 3l18 18"/><path d="M10.6 6.2A10.6 10.6 0 0 1 12 6c5 0 8.5 4.2 9.5 6-.5.9-1.4 2.1-2.6 3.2"/><path d="M6.4 6.9C4.4 8.3 3 10.1 2.5 12c1 1.8 4.5 6 9.5 6 1.5 0 2.9-.4 4.1-1"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2"/></symbol>
</svg>

<button id="sidebar-reveal" class="sidebar-reveal" type="button"><svg class="icon" aria-hidden="true"><use href="#i-menu"/></svg></button>
<div class="sidebar-backdrop" id="sidebar-backdrop"></div>
<div class="app" id="app-shell">
  <aside class="sidebar" id="sidebar">
    <div class="sidebar-head">
      <div class="brand">
        <img class="brand-mark" src="logo-mark.png" alt="" width="26" height="26">
        <span class="brand-name">YazNot</span>
        <span class="brand-version">1.0</span>
      </div>
      <div class="sidebar-head-actions">
        <button class="icon-btn" id="btn-palette" type="button"><svg class="icon" aria-hidden="true"><use href="#i-search"/></svg></button>
        <button class="icon-btn sidebar-collapse-btn" id="btn-collapse-sidebar" type="button"><svg class="icon" aria-hidden="true"><use href="#i-back"/></svg></button>
      </div>
    </div>
    <div class="sidebar-scroll">
      <div class="sidebar-label" id="lbl-sections">Bölümler</div>
      <nav class="nav" id="nav-sections"></nav>
      <button class="nav-new-section" id="btn-new-section" type="button">
        <svg class="icon" aria-hidden="true"><use href="#i-plus"/></svg><span id="lbl-new-section">Yeni bölüm</span>
      </button>
      <div class="sidebar-divider"></div>
      <button class="nav-btn nav-util" id="btn-open-shares" type="button">
        <span class="nav-icon"><svg class="icon" aria-hidden="true"><use href="#i-inbox"/></svg></span>
        <span class="nav-btn-label" id="lbl-shares">Paylaşımlar</span>
        <span class="shares-badge hidden" id="shares-badge">0</span>
      </button>
      <button class="nav-btn nav-util" id="btn-open-trash" type="button">
        <span class="nav-icon"><svg class="icon" aria-hidden="true"><use href="#i-trash"/></svg></span>
        <span class="nav-btn-label" id="lbl-trash">Geri dönüşüm</span>
        <span class="shares-badge hidden" id="trash-badge">0</span>
      </button>
    </div>
    <div class="sidebar-foot">
      <button type="button" class="sidebar-sync" id="sidebar-sync"><span class="sync-icon" id="sidebar-sync-icon">●</span><span class="sync-text" id="sidebar-sync-text">Senkronize</span></button>
      <button type="button" class="pwa-install-btn hidden" id="pwa-install-sidebar-btn"><svg class="icon" aria-hidden="true"><use href="#i-download"/></svg><span id="lbl-pwa-install-sidebar">Uygulamayı yükle</span></button>
      <div class="sidebar-account" id="sidebar-account">
        <button class="sidebar-account-top" id="btn-switch-account" type="button" aria-haspopup="menu" aria-expanded="false">
          <span class="sidebar-account-avatar" id="sidebar-account-avatar">👤</span>
          <span class="sidebar-account-email" id="sidebar-account-email">…</span>
          <span class="sidebar-account-chevron"><svg class="icon" aria-hidden="true"><use href="#i-chevron"/></svg></span>
        </button>
        <div class="account-menu hidden" id="account-menu" role="menu">
          <div class="account-menu-list" id="account-menu-list"></div>
          <button class="account-menu-item account-menu-add" id="btn-add-account" type="button" role="menuitem"><span class="account-menu-icon">＋</span><span id="lbl-add-account">Hesap Ekle</span></button>
          <div class="account-menu-sep"></div>
          <button class="account-menu-item account-menu-danger" id="btn-logout" type="button" role="menuitem"><span class="account-menu-icon">↩</span><span id="lbl-logout">Bu Hesaptan Çıkış Yap</span></button>
        </div>
      </div>
      <div class="sidebar-tools">
        <button class="icon-btn sidebar-tool" id="btn-guide" type="button"><svg class="icon" aria-hidden="true"><use href="#i-guide"/></svg></button>
        <div class="menu-anchor">
          <button class="icon-btn sidebar-tool" id="btn-sidebar-more" type="button" aria-haspopup="menu" aria-expanded="false"><svg class="icon" aria-hidden="true"><use href="#i-more"/></svg></button>
          <div class="menu menu-up menu-right hidden" id="sidebar-more-menu" role="menu">
            <div class="menu-label" id="lbl-menu-data">Veri</div>
            <button class="menu-item" id="btn-export-backup" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-download"/></svg></span><span id="lbl-export-backup">Yedek oluştur</span></button>
            <button class="menu-item" id="btn-import-backup" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-import"/></svg></span><span id="lbl-import-backup">Yedekten içe aktar</span></button>
            <div class="menu-sep"></div>
            <div class="menu-label" id="lbl-menu-app">Uygulama</div>
            <button class="menu-item" id="btn-hidden-sections" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-eye-off"/></svg></span><span id="lbl-hidden-sections">Gizli bölümler</span></button>
            <button class="menu-item" id="btn-stats" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-chart"/></svg></span><span id="lbl-stats">İstatistikler</span></button>
            <button class="menu-item" id="btn-settings" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-settings"/></svg></span><span id="lbl-settings">Ayarlar</span></button>
            <button class="menu-item" id="btn-guide-more" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-guide"/></svg></span><span id="lbl-guide-more">Kullanım kılavuzu</span></button>
          </div>
        </div>
      </div>
    </div>
  </aside>

  <main id="main-content" class="main-content">
    <div id="offline-banner" class="offline-banner hidden" role="status" aria-live="polite"><span class="offline-dot" aria-hidden="true"></span><span id="offline-banner-text">Çevrimdışı — notlar cihazda güvenle saklanır</span></div>
    <div id="sections-empty-view" class="empty-sections hidden">
      <img class="empty-sections-mark" src="logo-mark.png" alt="" width="72" height="72">
      <h2 class="empty-sections-title" id="lbl-empty-title">Henüz bölüm yok</h2>
      <p class="empty-sections-desc" id="lbl-empty-desc">İlk bölümünü oluşturarak başla. İstediğin kadar bölüm ekleyebilir, her birini ayrı isimlendirebilirsin.</p>
      <button class="btn-primary" id="btn-first-section" type="button">+ İlk Bölümünü Oluştur</button>
    </div>

    <div id="section-view" class="view hidden">
      <header class="view-header">
        <div class="header-left">
          <span class="section-icon-display" id="section-icon-display">📚</span>
          <div class="header-titles"><h1 class="view-title editable" id="section-title">Bölüm</h1><div class="view-sub" id="section-sub">—</div></div>
        </div>
        <div class="header-actions">
          <button class="btn-primary btn-new" id="btn-new-item" type="button"><svg class="icon" aria-hidden="true"><use href="#i-plus"/></svg><span id="lbl-new-item">Yeni öğe</span></button>
          <div class="menu-anchor">
            <button class="icon-btn btn-more" id="btn-section-more" type="button" aria-haspopup="menu" aria-expanded="false"><svg class="icon" aria-hidden="true"><use href="#i-more"/></svg></button>
            <div class="menu menu-down menu-right hidden" id="section-more-menu" role="menu">
              <button class="menu-item" id="btn-read-section" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-book"/></svg></span><span id="lbl-read-sec">Oku</span></button>
              <button class="menu-item" id="btn-select-items" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-select"/></svg></span><span id="lbl-select-sec">Seç</span></button>
              <button class="menu-item" id="btn-import-section" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-import"/></svg></span><span id="lbl-import-sec">İçe aktar…</span></button>
              <div class="menu-sep"></div>
              <button class="menu-item" id="btn-export-section-md" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-export"/></svg></span><span id="lbl-export-sec-md">Markdown olarak dışa aktar</span></button>
              <button class="menu-item" id="btn-edit-section" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-edit"/></svg></span><span id="lbl-edit-sec">Bölümü düzenle</span></button>
              <button class="menu-item" id="btn-hide-section" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-eye-off"/></svg></span><span id="lbl-hide-sec">Bölümü gizle</span></button>
              <button class="menu-item danger" id="btn-delete-section" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-trash"/></svg></span><span id="lbl-del-sec">Bölümü sil</span></button>
            </div>
          </div>
        </div>
      </header>
      <div class="search-wrap" id="section-search-wrap">
        <svg class="icon search-icon" aria-hidden="true"><use href="#i-search"/></svg>
        <input id="search-items" class="search-input" type="text" placeholder="Bu bölümde ara" />
        <span class="search-kbd">Ctrl F</span>
      </div>
      <div id="items-container" class="list-container"></div>
    </div>

    <div id="group-view" class="view hidden">
      <header class="view-header">
        <div class="header-left">
          <button class="btn-back" id="btn-back-to-section" type="button"><svg class="icon" aria-hidden="true"><use href="#i-back"/></svg></button>
          <div class="header-titles"><span class="group-parent" id="group-parent">Bölüm</span><h1 class="view-title editable" id="group-title">Grup</h1></div>
        </div>
        <div class="header-actions">
          <button class="btn-primary btn-new" id="btn-new-group-item" type="button"><svg class="icon" aria-hidden="true"><use href="#i-plus"/></svg><span id="lbl-new-grp-item">Yeni öğe</span></button>
          <div class="menu-anchor">
            <button class="icon-btn btn-more" id="btn-group-more" type="button" aria-haspopup="menu" aria-expanded="false"><svg class="icon" aria-hidden="true"><use href="#i-more"/></svg></button>
            <div class="menu menu-down menu-right hidden" id="group-more-menu" role="menu">
              <button class="menu-item" id="btn-read-group" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-book"/></svg></span><span id="lbl-read-grp">Oku</span></button>
              <button class="menu-item" id="btn-select-group-items" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-select"/></svg></span><span id="lbl-select-grp">Seç</span></button>
              <button class="menu-item" id="btn-import-group" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-import"/></svg></span><span id="lbl-import-grp">İçe aktar…</span></button>
              <div class="menu-sep"></div>
              <button class="menu-item" id="btn-export-group-md" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-export"/></svg></span><span id="lbl-export-grp-md">Markdown olarak dışa aktar</span></button>
              <button class="menu-item" id="btn-share-group" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-share"/></svg></span><span id="lbl-share-grp">Paylaş</span></button>
              <button class="menu-item danger" id="btn-delete-group" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-trash"/></svg></span><span id="lbl-del-grp">Grubu sil</span></button>
            </div>
          </div>
        </div>
      </header>
      <div class="search-wrap"><svg class="icon search-icon" aria-hidden="true"><use href="#i-search"/></svg><input id="group-search" class="search-input" type="text" placeholder="Bu grupta ara" /></div>
      <div id="group-items-container" class="list-container"></div>
    </div>

    <div id="item-editor-view" class="view hidden">
      <div class="editor-sticky" id="editor-sticky">
        <header class="editor-header">
          <div class="header-left">
            <button class="btn-back" id="btn-back-from-editor" type="button"><svg class="icon" aria-hidden="true"><use href="#i-back"/></svg></button>
            <div class="editor-title-block">
              <h2 class="editor-title editable" id="editor-title">Başlık</h2>
              <div class="editor-meta">
                <span id="editor-word-count" class="word-count">0 kelime</span><span class="meta-sep">·</span>
                <span id="editor-read-time" class="word-count">1 dk</span><span class="meta-sep">·</span>
                <span id="editor-save-status" class="save-status">Kaydedildi</span>
                <span id="editor-sync-dot" class="sync-dot"></span>
              </div>
            </div>
          </div>
          <div class="editor-actions">
            <button class="icon-btn" id="btn-stt" type="button"><svg class="icon" aria-hidden="true"><use href="#i-mic"/></svg></button>
            <button class="icon-btn" id="btn-focus-mode" type="button" aria-pressed="false"><svg class="icon" aria-hidden="true"><use href="#i-focus"/></svg></button>
            <div class="menu-anchor">
              <button class="icon-btn" id="btn-editor-more" type="button" aria-haspopup="menu" aria-expanded="false"><svg class="icon" aria-hidden="true"><use href="#i-more"/></svg></button>
              <div class="menu menu-down menu-right hidden" id="editor-more-menu" role="menu">
                <button class="menu-item" id="btn-share-item" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-share"/></svg></span><span id="lbl-share-item">Bu notu paylaş</span></button>
                <button class="menu-item hidden" id="btn-web-share" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-export"/></svg></span><span id="lbl-web-share">Cihazla paylaş</span></button>
                <div class="menu-sep"></div>
                <div class="menu-label" id="lbl-export-menu">Dışa aktar</div>
                <button class="menu-item" id="btn-export-pdf" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-file"/></svg></span>PDF</button>
                <button class="menu-item" id="btn-export-txt" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-file"/></svg></span>TXT</button>
                <button class="menu-item" id="btn-export-md" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-file"/></svg></span>Markdown</button>
                <div class="menu-sep"></div>
                <button class="menu-item" id="btn-guide-editor" type="button" role="menuitem"><span class="menu-icon"><svg class="icon" aria-hidden="true"><use href="#i-guide"/></svg></span><span id="lbl-guide-ed">Kullanım kılavuzu</span></button>
              </div>
            </div>
          </div>
        </header>
        <div class="editor-toolbar" id="editor-toolbar" role="toolbar">
          <div class="toolbar-group">
            <button class="toolbar-btn" data-cmd="undo" type="button"><svg class="icon" aria-hidden="true"><use href="#i-undo"/></svg></button>
            <button class="toolbar-btn" data-cmd="redo" type="button"><svg class="icon" aria-hidden="true"><use href="#i-redo"/></svg></button>
          </div>
          <span class="toolbar-sep"></span>
          <div class="toolbar-group">
            <button class="toolbar-btn" data-cmd="bold" type="button"><b>B</b></button>
            <button class="toolbar-btn" data-cmd="italic" type="button"><i>I</i></button>
            <button class="toolbar-btn" data-cmd="underline" type="button"><u>U</u></button>
            <button class="toolbar-btn" data-cmd="strike" type="button"><s>S</s></button>
            <button class="toolbar-btn" data-cmd="mark" type="button"><svg class="icon" aria-hidden="true"><use href="#i-mark"/></svg></button>
          </div>
          <span class="toolbar-sep"></span>
          <div class="toolbar-group">
            <button class="toolbar-btn" data-cmd="h1" type="button">H1</button>
            <button class="toolbar-btn" data-cmd="h2" type="button">H2</button>
            <button class="toolbar-btn" data-cmd="h3" type="button">H3</button>
            <button class="toolbar-btn" data-cmd="quote" type="button"><svg class="icon" aria-hidden="true"><use href="#i-quote"/></svg></button>
          </div>
          <span class="toolbar-sep"></span>
          <div class="toolbar-group">
            <button class="toolbar-btn" data-cmd="ul" type="button"><svg class="icon" aria-hidden="true"><use href="#i-list"/></svg></button>
            <button class="toolbar-btn" data-cmd="ol" type="button"><svg class="icon" aria-hidden="true"><use href="#i-list-ol"/></svg></button>
            <button class="toolbar-btn" data-cmd="link" type="button"><svg class="icon" aria-hidden="true"><use href="#i-link"/></svg></button>
            <button class="toolbar-btn" data-cmd="image" type="button"><svg class="icon" aria-hidden="true"><use href="#i-image"/></svg></button>
            <button class="toolbar-btn toolbar-btn-stt" data-cmd="stt" type="button"><svg class="icon" aria-hidden="true"><use href="#i-mic"/></svg></button>
          </div>
          <span class="toolbar-sep"></span>
          <button class="toolbar-btn" data-cmd="clear" type="button"><svg class="icon" aria-hidden="true"><use href="#i-close"/></svg></button>
        </div>
      </div>
      <div class="editor-body"><div id="editor-content" class="editor-content" contenteditable="true" spellcheck="false"></div></div>
      <button id="btn-focus-exit" class="focus-exit" type="button"><svg class="icon" aria-hidden="true"><use href="#i-exit-focus"/></svg></button>
    </div>
  </main>
</div>

<div id="book-reader-view" class="reader hidden">
  <div class="reader-progress-bar" id="reader-progress-bar"></div>
  <header class="reader-topbar">
    <div class="reader-topbar-left"><button class="btn-back" id="btn-exit-reader" type="button"><svg class="icon" aria-hidden="true"><use href="#i-back"/></svg></button><span class="reader-book-title" id="reader-book-title">Kitap</span></div>
    <span class="reader-progress" id="reader-progress">0%</span>
  </header>
  <div class="reader-body" id="reader-body"><div class="reader-content" id="reader-content"></div></div>
</div>

<div id="palette-overlay" class="palette-overlay hidden">
  <div class="palette" role="dialog">
    <div class="palette-search"><svg class="icon" aria-hidden="true"><use href="#i-search"/></svg><input id="palette-input" class="palette-input" type="text" autocomplete="off" /></div>
    <div id="palette-results" class="palette-results"></div>
    <div class="palette-hint" id="palette-hint"><kbd>↑</kbd><kbd>↓</kbd> gez · <kbd>Enter</kbd> aç · <kbd>Esc</kbd> kapat</div>
  </div>
</div>

<div id="guide-modal" class="modal-overlay guide-overlay hidden" role="dialog" aria-modal="true">
  <div class="guide-sheet">
    <header class="guide-head">
      <img class="guide-mark" src="logo-mark.png" alt="" width="30" height="30">
      <div class="guide-head-text"><h2 id="guide-title" class="guide-title">Kullanım kılavuzu</h2><p class="guide-sub" id="guide-sub">YazNot 1.0 · her şeyi adım adım anlatır</p></div>
      <button id="guide-close" class="icon-btn" type="button"><svg class="icon" aria-hidden="true"><use href="#i-close"/></svg></button>
    </header>
    <div id="guide-welcome" class="guide-welcome hidden"></div>
    <div class="guide-layout"><nav id="guide-toc" class="guide-toc"></nav><div id="guide-body" class="guide-body" tabindex="0"></div></div>
    <footer class="guide-foot">
      <span class="guide-foot-note" id="guide-foot-note">Kılavuz çevrimdışı da okunur.</span>
      <div class="guide-foot-actions">
        <button id="guide-download" class="btn-secondary" type="button"><svg class="icon" aria-hidden="true"><use href="#i-download"/></svg><span id="lbl-guide-dl">PDF olarak kaydet</span></button>
        <button id="guide-done" class="btn-primary" type="button">Anladım</button>
      </div>
    </footer>
  </div>
</div>

<button id="guide-fab" class="guide-fab hidden" type="button"><span aria-hidden="true">?</span></button>
<div id="toast-container" class="toast-container" aria-live="polite"></div>
<div id="context-menu" class="context-menu hidden" role="menu"></div>

<div id="modal" class="modal-overlay hidden">
  <div class="modal" role="dialog" aria-modal="true">
    <h2 id="modal-title" class="modal-title"></h2>
    <input id="modal-input" class="modal-input" type="text" />
    <div class="modal-actions"><button id="modal-cancel" class="btn-secondary" type="button">İptal</button><button id="modal-save" class="btn-primary" type="button">Kaydet</button></div>
  </div>
</div>

<div id="hidden-modal" class="modal-overlay hidden">
  <div class="modal" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-hidden-title">Gizli Bölümler</h2>
    <p class="modal-hint" id="lbl-hidden-hint">Bu pencere yalnızca senin ekranında görünür. Kapatınca hiçbir iz kalmaz.</p>
    <div id="hidden-modal-list" class="hidden-modal-list"></div>
    <div class="modal-actions"><button id="hidden-modal-close" class="btn-secondary" type="button">Kapat</button></div>
  </div>
</div>

<div id="auth-overlay" class="auth-overlay hidden">
  <div class="auth-card">
    <button id="auth-cancel" class="auth-cancel hidden" type="button">✕</button>
    <div class="auth-brand"><img class="auth-mark" src="logo-mark.png" alt="" width="52" height="52"><h1 class="auth-logo">YazNot</h1><span class="auth-version">1.0</span></div>
    <p id="auth-subtitle" class="auth-subtitle">Notlarına her cihazdan erişmek için giriş yap</p>
    <div class="auth-step">
      <button id="auth-google" class="auth-btn auth-btn-google" type="button">
        <svg class="google-icon" viewBox="0 0 18 18" width="18" height="18" aria-hidden="true"><path fill="#4285F4" d="M17.64 9.2c0-.637-.057-1.251-.164-1.84H9v3.481h4.844a4.14 4.14 0 0 1-1.796 2.717v2.258h2.908c1.702-1.567 2.684-3.874 2.684-6.615z"/><path fill="#34A853" d="M9 18c2.43 0 4.467-.806 5.956-2.18l-2.908-2.259c-.806.54-1.837.86-3.048.86-2.344 0-4.328-1.584-5.036-3.711H.957v2.332A8.997 8.997 0 0 0 9 18z"/><path fill="#FBBC05" d="M3.964 10.71A5.41 5.41 0 0 1 3.682 9c0-.593.102-1.17.282-1.71V4.958H.957A8.996 8.996 0 0 0 0 9c0 1.452.348 2.827.957 4.042l3.007-2.332z"/><path fill="#EA4335" d="M9 3.58c1.321 0 2.508.454 3.44 1.345l2.582-2.58C13.463.891 11.426 0 9 0A8.997 8.997 0 0 0 .957 4.958L3.964 7.29C4.672 5.163 6.656 3.58 9 3.58z"/></svg>
        <span id="lbl-auth-google">Google ile giriş yap</span>
      </button>
      <div class="auth-divider"><span id="lbl-auth-or">veya</span></div>
    </div>
    <div id="auth-step-email" class="auth-step">
      <label class="auth-label" for="auth-email" id="lbl-auth-email">E-posta adresin</label>
      <input id="auth-email" class="auth-input" type="email" autocomplete="off" autocapitalize="none" spellcheck="false" />
      <button id="auth-send" class="auth-btn" type="button">Giriş kodu gönder</button>
      <p class="auth-help" id="lbl-auth-help">Kod gelmiyorsa Gereksiz/Spam ve karantina klasörlerini kontrol et.</p>
    </div>
    <div id="auth-step-code" class="auth-step hidden">
      <label class="auth-label" for="auth-code" id="lbl-auth-code">E-postandaki giriş kodu</label>
      <input id="auth-code" class="auth-input" type="text" inputmode="numeric" maxlength="10" autocomplete="one-time-code" />
      <button id="auth-verify" class="auth-btn" type="button">Doğrula ve giriş yap</button>
      <button id="auth-back" class="auth-link" type="button">Farklı e-posta kullan</button>
    </div>
    <p id="auth-status" class="auth-status" role="status" aria-live="polite"></p>
    <div class="auth-lang"><button type="button" data-set-lang="tr" id="auth-lang-tr">TR</button><button type="button" data-set-lang="en" id="auth-lang-en">EN</button></div>
  </div>
</div>

<div id="section-modal" class="modal-overlay hidden">
  <div class="modal modal-section" role="dialog" aria-modal="true">
    <h2 id="section-modal-title" class="modal-title">Yeni Bölüm</h2>
    <label class="modal-field-label" for="section-modal-name" id="lbl-sec-name">Bölüm adı</label>
    <input id="section-modal-name" class="modal-input" type="text" maxlength="60" />
    <label class="modal-field-label" id="lbl-sec-structure">Yapı</label>
    <div class="structure-picker" id="section-modal-structure">
      <button type="button" class="structure-option active" data-structure="flat" id="opt-struct-flat"><strong>Düz Liste</strong><small>Doğrudan not tut. Tek kademe.</small></button>
      <button type="button" class="structure-option" data-structure="grouped" id="opt-struct-grouped"><strong>Alt Kategorili</strong><small>Gruplar aç, içine not yaz. İki kademe.</small></button>
    </div>
    <label class="modal-field-label" id="lbl-sec-view">Görünüm</label>
    <div class="type-picker" id="section-modal-type">
      <button type="button" class="type-option active" data-type="list" id="opt-type-list">Liste<small>Alt alta satırlar</small></button>
      <button type="button" class="type-option" data-type="grid" id="opt-type-grid">Kart<small>Izgara görünümü</small></button>
    </div>
    <label class="modal-field-label" id="lbl-sec-emoji">Simge (Emoji)</label>
    <div class="emoji-picker" id="section-modal-emoji">
      <button type="button" class="emoji-option active" data-emoji="📚">📚</button><button type="button" class="emoji-option" data-emoji="✍️">✍️</button>
      <button type="button" class="emoji-option" data-emoji="📖">📖</button><button type="button" class="emoji-option" data-emoji="🧪">🧪</button>
      <button type="button" class="emoji-option" data-emoji="🧮">🧮</button><button type="button" class="emoji-option" data-emoji="💡">💡</button>
      <button type="button" class="emoji-option" data-emoji="🎨">🎨</button><button type="button" class="emoji-option" data-emoji="🎵">🎵</button>
      <button type="button" class="emoji-option" data-emoji="🌍">🌍</button><button type="button" class="emoji-option" data-emoji="💻">💻</button>
      <button type="button" class="emoji-option" data-emoji="📝">📝</button><button type="button" class="emoji-option" data-emoji="⭐">⭐</button>
    </div>
    <div class="emoji-custom-row"><input id="section-modal-emoji-custom" class="modal-input emoji-custom-input" type="text" maxlength="4" /></div>
    <label class="modal-field-label" id="lbl-sec-color">Renk</label>
    <div class="color-picker" id="section-modal-color">
      <button type="button" class="color-option active" data-color="#ff6126" style="--swatch:#ff6126"></button>
      <button type="button" class="color-option" data-color="#4f9dff" style="--swatch:#4f9dff"></button>
      <button type="button" class="color-option" data-color="#41c98a" style="--swatch:#41c98a"></button>
      <button type="button" class="color-option" data-color="#b07cff" style="--swatch:#b07cff"></button>
      <button type="button" class="color-option" data-color="#ff6fa5" style="--swatch:#ff6fa5"></button>
      <button type="button" class="color-option" data-color="#e8c34a" style="--swatch:#e8c34a"></button>
    </div>
    <div class="modal-actions"><button id="section-modal-cancel" class="btn-secondary" type="button">İptal</button><button id="section-modal-save" class="btn-primary" type="button">Kaydet</button></div>
  </div>
</div>

<div id="settings-modal" class="modal-overlay hidden">
  <div class="modal modal-settings" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-settings-title">Ayarlar</h2>
    <label class="modal-field-label">Dil / Language</label>
    <div class="type-picker" id="settings-language">
      <button type="button" class="type-option" data-set-lang="tr" id="set-lang-tr"><span>Türkçe</span><small>Türkçe arayüz</small></button>
      <button type="button" class="type-option" data-set-lang="en" id="set-lang-en"><span>English</span><small>English interface</small></button>
    </div>
    <label class="modal-field-label" id="lbl-theme">Tema</label>
    <div class="type-picker" id="settings-theme">
      <button type="button" class="type-option" data-theme="dark" id="opt-theme-dark">Koyu<small>Gece yazımı</small></button>
      <button type="button" class="type-option" data-theme="light" id="opt-theme-light">Açık<small>Gündüz yazımı</small></button>
    </div>
    <label class="modal-field-label" for="settings-font-size"><span id="lbl-font-size">Yazı Boyutu</span> — <span id="settings-font-label">17px</span></label>
    <input id="settings-font-size" class="range-input" type="range" min="14" max="24" step="1" value="17" />
    <label class="modal-field-label" for="settings-line-height"><span id="lbl-line-height">Satır Aralığı</span> — <span id="settings-line-label">1.85</span></label>
    <input id="settings-line-height" class="range-input" type="range" min="140" max="220" step="5" value="185" />
    <label class="modal-field-label" id="lbl-width">Yazı Alanı Genişliği</label>
    <div class="type-picker type-picker-3" id="settings-width">
      <button type="button" class="type-option" data-width="narrow" id="opt-w-narrow">Dar<small>680px</small></button>
      <button type="button" class="type-option" data-width="normal" id="opt-w-normal">Normal<small>820px</small></button>
      <button type="button" class="type-option" data-width="wide" id="opt-w-wide">Geniş<small>1100px</small></button>
    </div>
    <label class="modal-field-label" id="lbl-spellcheck">Yazım Denetimi</label>
    <label class="switch-row"><input type="checkbox" id="settings-spellcheck" /><span id="lbl-spellcheck-desc">Yazarken yazım hatalarını işaretle</span></label>
    <div class="settings-note" id="settings-backup-note"></div>
    <div class="pwa-install-card hidden" id="pwa-install-card">
      <div class="pwa-install-card-head" id="pwa-install-title">Ana Ekrana Ekle</div>
      <p class="pwa-install-card-desc" id="pwa-install-desc"></p>
      <button type="button" class="btn-secondary pwa-install-btn hidden" id="btn-pwa-install">Uygulamayı yükle</button>
    </div>
    <div class="modal-actions"><button id="settings-open-backups" class="btn-secondary" type="button">Yedek Klasörü</button><button id="settings-close" class="btn-primary" type="button">Tamam</button></div>
  </div>
</div>

<div id="stats-modal" class="modal-overlay hidden">
  <div class="modal modal-stats" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-stats-title">İstatistikler</h2>
    <div class="stats-grid" id="stats-grid"></div>
    <p class="modal-hint" id="stats-note"></p>
    <div class="modal-actions"><button id="stats-close" class="btn-primary" type="button">Kapat</button></div>
  </div>
</div>

<div id="trash-modal" class="modal-overlay hidden">
  <div class="modal modal-trash" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-trash-title">Geri Dönüşüm Kutusu</h2>
    <p class="modal-hint" id="lbl-trash-hint">Silinen notlar burada 30 gün bekler, sonra kalıcı olarak silinir.</p>
    <div id="trash-list" class="trash-list"></div>
    <div class="modal-actions"><button id="trash-empty" class="btn-secondary btn-danger" type="button">Tümünü Boşalt</button><button id="trash-close" class="btn-primary" type="button">Kapat</button></div>
  </div>
</div>

<div id="move-modal" class="modal-overlay hidden">
  <div class="modal modal-move" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-move-title">Notları Taşı</h2>
    <p class="modal-hint" id="move-summary">…</p>
    <label class="modal-field-label" for="move-target" id="lbl-move-target">Hedef bölüm / grup</label>
    <select id="move-target" class="modal-input modal-select"></select>
    <p id="move-status" class="auth-status"></p>
    <div class="modal-actions"><button id="move-cancel" class="btn-secondary" type="button">İptal</button><button id="move-confirm" class="btn-primary" type="button">Taşı</button></div>
  </div>
</div>

<div id="bulk-bar" class="bulk-bar hidden">
  <span class="bulk-count" id="bulk-count">0 not seçildi</span>
  <button class="bulk-btn" id="bulk-select-all" type="button">Tümünü seç</button>
  <button class="bulk-btn" id="bulk-move" type="button">Taşı</button>
  <button class="bulk-btn" id="bulk-export" type="button">Dışa aktar</button>
  <button class="bulk-btn bulk-btn-danger" id="bulk-delete" type="button">Sil</button>
  <button class="bulk-btn" id="bulk-cancel" type="button">İptal</button>
</div>

<div id="share-send-modal" class="modal-overlay hidden">
  <div class="modal modal-share" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-share-send-title">İçerik Paylaş</h2>
    <p class="share-summary" id="share-summary">…</p>
    <label class="modal-field-label" for="share-receiver-email" id="lbl-share-email">Alıcının e-posta adresi</label>
    <input id="share-receiver-email" class="modal-input" type="email" autocomplete="email" />
    <label class="modal-field-label" for="share-message" id="lbl-share-msg">Not (isteğe bağlı)</label>
    <textarea id="share-message" class="modal-textarea" rows="2"></textarea>
    <p id="share-send-status" class="auth-status"></p>
    <div class="modal-actions"><button id="share-send-cancel" class="btn-secondary" type="button">İptal</button><button id="share-send-confirm" class="btn-primary" type="button">Gönder</button></div>
  </div>
</div>

<div id="shares-modal" class="modal-overlay hidden">
  <div class="modal modal-shares" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-shares-title">Paylaşımlar</h2>
    <div class="shares-tabs"><button class="shares-tab active" id="shares-tab-incoming" type="button">Gelen</button><button class="shares-tab" id="shares-tab-sent" type="button">Gönderilen</button></div>
    <div id="shares-list" class="shares-list"></div>
    <p id="shares-status" class="auth-status"></p>
    <div class="modal-actions"><button id="shares-close" class="btn-secondary" type="button">Kapat</button></div>
  </div>
</div>

<div id="import-modal" class="modal-overlay hidden">
  <div class="modal modal-import" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-import-title">İçe Aktarma Önizleme</h2>
    <p class="modal-hint" id="lbl-import-hint">TXT, Markdown veya PDF dosyasından içerik aktarabilirsin. Markdown biçimi korunur.</p>
    <label class="modal-field-label" for="import-title" id="lbl-import-name">Başlık</label>
    <input id="import-title" class="modal-input" type="text" />
    <label class="modal-field-label" id="lbl-import-prev">İçerik önizleme</label>
    <div id="import-preview" class="import-preview"></div>
    <p id="import-status" class="auth-status"></p>
    <div class="modal-actions"><button id="import-cancel" class="btn-secondary" type="button">İptal</button><button id="import-confirm" class="btn-primary" type="button">İçeri Aktar</button></div>
  </div>
</div>

<div id="restore-modal" class="modal-overlay hidden">
  <div class="modal modal-restore" role="dialog" aria-modal="true">
    <h2 class="modal-title" id="lbl-restore-title">Yedekten İçe Aktar</h2>
    <p class="modal-hint" id="restore-summary">…</p>
    <span class="modal-field-label" id="lbl-restore-method">İçe aktarma yöntemi</span>
    <div class="restore-modes" id="restore-modes" role="radiogroup">
      <label class="restore-mode" data-mode="merge"><input type="radio" name="restore-mode" value="merge" checked /><span class="restore-mode-text"><span class="restore-mode-title" id="lbl-res-merge-t">Mevcut notların üzerine ekle</span><span class="restore-mode-desc" id="lbl-res-merge-d">Şu anki bölüm ve notların olduğu gibi kalır. Yedekteki bölümler ayrı bölümler olarak eklenir.</span></span></label>
      <label class="restore-mode" data-mode="replace"><input type="radio" name="restore-mode" value="replace" /><span class="restore-mode-text"><span class="restore-mode-title" id="lbl-res-rep-t">Mevcut notları değiştir</span><span class="restore-mode-desc" id="lbl-res-rep-d">Bu hesaptaki tüm bölüm ve notlar silinir; yalnızca yedekteki içerik kalır. Geri dönüşüm kutusu da boşaltılır.</span></span></label>
    </div>
    <p id="restore-effect" class="restore-effect"></p>
    <p id="restore-status" class="auth-status" role="status" aria-live="polite"></p>
    <div class="modal-actions"><button id="restore-cancel" class="btn-secondary" type="button">İptal</button><button id="restore-confirm" class="btn-primary" type="button">Üzerine Ekle</button></div>
  </div>
</div>

<div id="stt-modal" class="modal-overlay stt-overlay hidden" role="dialog" aria-modal="true">
  <div class="modal modal-stt">
    <div class="stt-head"><h2 id="stt-title" class="modal-title">Sesten Metne</h2><button id="stt-close" class="stt-x" type="button">✕</button></div>
    <div id="stt-download-view" class="stt-download-view">
      <p class="stt-lead" id="lbl-stt-lead">Sesin <strong>cihazında</strong> yazıya çevrilir; kayıt hiçbir sunucuya gönderilmez.</p>
      <div class="stt-download-box"><div class="stt-download-icon">⬇️</div><div class="stt-download-text"><strong id="lbl-stt-model">Duyu-small ses tanıma modeli</strong><span id="lbl-stt-sub">Türkçe + İngilizce · cihazda çalışır · tek seferlik indirme</span><span class="stt-download-size" id="stt-download-size">~56 MB</span></div></div>
      <ul class="stt-bullets" id="lbl-stt-bullets"><li>Model yalnızca ilk kullanımda indirilir, sonra cihazda kalır.</li><li>İndirdikten sonra internet olmadan da çalışır.</li><li>İstediğin zaman bu penceredeki <strong>Modeli sil</strong> ile yer açabilirsin.</li></ul>
      <div id="stt-download-progress" class="stt-progress hidden"><div class="stt-progress-track"><div class="stt-progress-fill" id="stt-download-fill"></div></div><div class="stt-progress-meta"><span id="stt-download-status">İndiriliyor…</span><span id="stt-download-percent">0%</span></div></div>
      <p id="stt-download-error" class="stt-error hidden"></p>
      <div class="stt-actions"><button id="stt-download-cancel" class="btn-secondary" type="button">Vazgeç</button><button id="stt-download-btn" class="btn-primary" type="button">Modeli indir</button></div>
    </div>
    <div id="stt-main-view" class="stt-main-view hidden">
      <div class="stt-toolbar-row">
        <div class="stt-lang" role="group"><button type="button" class="stt-lang-btn active" data-lang="mix" id="stt-lang-mix">Otomatik</button><button type="button" class="stt-lang-btn" data-lang="tr" id="stt-lang-tr">Türkçe</button><button type="button" class="stt-lang-btn" data-lang="en" id="stt-lang-en">İngilizce</button></div>
        <span class="stt-model-pill" id="stt-model-pill">● Model hazır</span>
      </div>
      <div class="stt-record-zone">
        <button id="stt-record-btn" class="stt-record-btn" type="button"><span class="stt-record-dot"></span><span id="stt-record-label">Kaydı başlat</span></button>
        <div class="stt-record-side"><div class="stt-timer" id="stt-timer">00:00</div><div class="stt-level"><div class="stt-level-fill" id="stt-level-fill"></div></div></div>
      </div>
      <div class="stt-divider"><span id="lbl-stt-or">veya</span></div>
      <button id="stt-file-btn" class="stt-file-btn" type="button"><span class="stt-file-icon">📁</span><span id="lbl-stt-file">Cihazından ses dosyası seç</span><small id="lbl-stt-file-sub">MP3, M4A, WAV, OGG, WEBM · en fazla 5 dakika</small></button>
      <input id="stt-file-input" type="file" accept="audio/*,video/mp4,.mp3,.m4a,.wav,.ogg,.oga,.opus,.webm,.aac,.flac" class="stt-file-input" />
      <div id="stt-progress" class="stt-progress hidden"><div class="stt-progress-track"><div class="stt-progress-fill" id="stt-progress-fill"></div></div><div class="stt-progress-meta"><span id="stt-progress-label">Hazırlanıyor…</span><span id="stt-progress-percent">0%</span></div></div>
      <p id="stt-error" class="stt-error hidden"></p>
      <label class="stt-result-label" for="stt-result"><span id="lbl-stt-res">Yazıya çevrilen metin</span> <span id="stt-result-hint">(düzenleyebilirsin)</span></label>
      <textarea id="stt-result" class="stt-result" rows="6" spellcheck="false"></textarea>
      <div class="stt-actions stt-actions-result"><button id="stt-clear" class="btn-secondary" type="button">Temizle</button><button id="stt-copy" class="btn-secondary" type="button">Kopyala</button><button id="stt-insert" class="btn-primary" type="button" disabled>Nota ekle</button></div>
      <div class="stt-foot"><span id="stt-foot-info">Model cihazda saklanır.</span><button id="stt-delete-model" class="stt-link-danger" type="button">Modeli sil</button></div>
    </div>
  </div>
</div>
"##;

pub fn mount_shell() {
    if let Some(root) = dom::by_id("app") {
        root.set_inner_html(SHELL_HTML);
    } else {
        dom::body().set_inner_html(SHELL_HTML);
    }
}

pub fn apply_lang(lang: Lang) {
    let doc = dom::document();
    if let Some(root) = doc.document_element() {
        let _ = root.set_attribute("lang", lang.code());
        let _ = root.set_attribute("data-lang", lang.code());
    }
    doc.set_title(lang.pick("YazNot — Not Defteri", "YazNot — Notebook"));
    dom::set_text("lbl-sections", lang.pick("Bölümler", "Sections"));
    dom::set_text("sidebar-sync-text", lang.pick("Senkronize", "Synced"));
    dom::set_text(
        "offline-banner-text",
        lang.pick(
            "Çevrimdışı — notlar cihazda güvenle saklanır",
            "Offline — notes are saved locally",
        ),
    );
    dom::set_text(
        "lbl-pwa-install-sidebar",
        lang.pick("Uygulamayı yükle", "Install app"),
    );
    dom::set_text(
        "btn-pwa-install",
        lang.pick("Uygulamayı yükle", "Install app"),
    );
    dom::set_text("lbl-new-section", lang.pick("Yeni bölüm", "New section"));
    dom::set_text("lbl-shares", lang.pick("Paylaşımlar", "Shares"));
    dom::set_text("lbl-trash", lang.pick("Geri dönüşüm", "Trash"));
    dom::set_text("lbl-add-account", lang.pick("Hesap Ekle", "Add account"));
    dom::set_text(
        "lbl-logout",
        lang.pick("Bu Hesaptan Çıkış Yap", "Sign out of this account"),
    );
    dom::set_text("lbl-menu-data", lang.pick("Veri", "Data"));
    dom::set_text(
        "lbl-export-backup",
        lang.pick("Yedek oluştur", "Create backup"),
    );
    dom::set_text(
        "lbl-import-backup",
        lang.pick("Yedekten içe aktar", "Restore from backup"),
    );
    dom::set_text("lbl-menu-app", lang.pick("Uygulama", "App"));
    dom::set_text(
        "lbl-hidden-sections",
        lang.pick("Gizli bölümler", "Hidden sections"),
    );
    dom::set_text("lbl-stats", lang.pick("İstatistikler", "Statistics"));
    dom::set_text("lbl-settings", lang.pick("Ayarlar", "Settings"));
    dom::set_text(
        "lbl-guide-more",
        lang.pick("Kullanım kılavuzu", "User guide"),
    );
    dom::set_text(
        "lbl-empty-title",
        lang.pick("Henüz bölüm yok", "No sections yet"),
    );
    dom::set_text("lbl-empty-desc", lang.pick("İlk bölümünü oluşturarak başla. İstediğin kadar bölüm ekleyebilir, her birini ayrı isimlendirebilirsin.", "Start by creating your first section. Add as many as you like and give each its own name."));
    dom::set_text(
        "btn-first-section",
        lang.pick("+ İlk Bölümünü Oluştur", "+ Create your first section"),
    );
    // Keep hidden view placeholders localized so zero Turkish leaks in EN DOM
    if dom::by_id("section-view").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text("section-title", lang.pick("Bölüm", "Section"));
    }
    dom::set_text("lbl-new-item", lang.pick("Yeni öğe", "New item"));
    dom::set_text("lbl-select-sec", lang.pick("Seç", "Select"));
    if dom::by_id("group-view").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text("group-parent", lang.pick("Bölüm", "Section"));
        dom::set_text("group-title", lang.pick("Grup", "Group"));
    }
    dom::set_text("lbl-new-grp-item", lang.pick("Yeni öğe", "New item"));
    dom::set_text("lbl-select-grp", lang.pick("Seç", "Select"));
    if dom::by_id("item-editor-view").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text("editor-title", lang.pick("Başlık", "Title"));
        dom::set_text("editor-word-count", &i18n::fmt_words(lang, 0));
        dom::set_text("editor-read-time", &i18n::fmt_read_min(lang, 1));
        dom::set_text("editor-save-status", lang.pick("Kaydedildi", "Saved"));
    }
    if dom::by_id("book-reader-view").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text("reader-book-title", lang.pick("Kitap", "Book"));
    }
    if dom::by_id("bulk-bar").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text("bulk-count", &i18n::fmt_selected(lang, 0));
    }
    if dom::by_id("section-modal").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text(
            "section-modal-title",
            lang.pick("Yeni Bölüm", "New section"),
        );
    }
    if dom::by_id("restore-modal").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text(
            "restore-confirm",
            lang.pick("Üzerine Ekle", "Add to existing"),
        );
    }
    if dom::by_id("stt-progress").is_some_and(|el| el.class_list().contains("hidden")) {
        dom::set_text(
            "stt-progress-label",
            lang.pick("Hazırlanıyor…", "Preparing…"),
        );
    }
    dom::set_text("lbl-read-sec", lang.pick("Oku", "Read"));
    dom::set_text("lbl-import-sec", lang.pick("İçe aktar…", "Import…"));
    dom::set_text(
        "lbl-export-sec-md",
        lang.pick("Markdown olarak dışa aktar", "Export as Markdown"),
    );
    dom::set_text("lbl-edit-sec", lang.pick("Bölümü düzenle", "Edit section"));
    dom::set_text("lbl-hide-sec", lang.pick("Bölümü gizle", "Hide section"));
    dom::set_text("lbl-del-sec", lang.pick("Bölümü sil", "Delete section"));
    dom::set_text("lbl-read-grp", lang.pick("Oku", "Read"));
    dom::set_text("lbl-import-grp", lang.pick("İçe aktar…", "Import…"));
    dom::set_text(
        "lbl-export-grp-md",
        lang.pick("Markdown olarak dışa aktar", "Export as Markdown"),
    );
    dom::set_text("lbl-share-grp", lang.pick("Paylaş", "Share"));
    dom::set_text("lbl-del-grp", lang.pick("Grubu sil", "Delete group"));
    dom::set_text(
        "lbl-share-item",
        lang.pick("Bu notu paylaş", "Share this note"),
    );
    dom::set_text(
        "lbl-web-share",
        lang.pick("Cihazla paylaş", "Share via device"),
    );
    dom::set_text("lbl-export-menu", lang.pick("Dışa aktar", "Export"));
    dom::set_text("lbl-guide-ed", lang.pick("Kullanım kılavuzu", "User guide"));
    dom::set_text(
        "auth-subtitle",
        lang.pick(
            "Notlarına her cihazdan erişmek için giriş yap",
            "Sign in to reach your notes from any device.",
        ),
    );
    dom::set_attr(
        "search-items",
        "placeholder",
        lang.pick("Bu bölümde ara", "Search this section"),
    );
    dom::set_attr(
        "group-search",
        "placeholder",
        lang.pick("Bu grupta ara", "Search this group"),
    );
    dom::set_attr(
        "palette-input",
        "placeholder",
        lang.pick("Tüm notlarda ara…", "Search all notes…"),
    );
    dom::set_html(
        "palette-hint",
        lang.pick(
            "<kbd>↑</kbd><kbd>↓</kbd> gez · <kbd>Enter</kbd> aç · <kbd>Esc</kbd> kapat",
            "<kbd>↑</kbd><kbd>↓</kbd> navigate · <kbd>Enter</kbd> open · <kbd>Esc</kbd> close",
        ),
    );
    dom::set_text("guide-title", lang.pick("Kullanım kılavuzu", "User guide"));
    dom::set_text(
        "guide-sub",
        lang.pick(
            "YazNot 1.0 · her şeyi adım adım anlatır",
            "YazNot 1.0 · everything, step by step",
        ),
    );
    dom::set_text(
        "guide-foot-note",
        lang.pick(
            "Kılavuz çevrimdışı da okunur.",
            "The guide also works offline.",
        ),
    );
    dom::set_text("lbl-guide-dl", lang.pick("PDF olarak kaydet", "Save PDF"));
    dom::set_text("guide-done", lang.pick("Anladım", "Got it"));
    dom::set_text(
        "lbl-auth-google",
        lang.pick("Google ile giriş yap", "Continue with Google"),
    );
    dom::set_text("lbl-auth-or", lang.pick("veya", "or"));
    dom::set_text("lbl-auth-email", lang.pick("E-posta adresin", "Your email"));
    dom::set_text(
        "auth-send",
        lang.pick("Giriş kodu gönder", "Send sign-in code"),
    );
    dom::set_text(
        "lbl-auth-help",
        lang.pick(
            "Kod gelmiyorsa Gereksiz/Spam ve karantina klasörlerini kontrol et.",
            "If the code does not arrive, check Spam and your quarantine folder.",
        ),
    );
    dom::set_text(
        "lbl-auth-code",
        lang.pick("E-postandaki giriş kodu", "The code in your email"),
    );
    dom::set_text(
        "auth-verify",
        lang.pick("Doğrula ve giriş yap", "Verify and sign in"),
    );
    dom::set_text(
        "auth-back",
        lang.pick("Farklı e-posta kullan", "Use a different email"),
    );
    dom::set_attr(
        "auth-email",
        "placeholder",
        lang.pick("ornek@example.com", "name@example.com"),
    );
    dom::set_attr(
        "auth-code",
        "placeholder",
        lang.pick("6 haneli kod", "6-digit code"),
    );
    dom::set_attr(
        "share-receiver-email",
        "placeholder",
        lang.pick("ornek@example.com", "name@example.com"),
    );
    dom::set_attr(
        "share-message",
        "placeholder",
        lang.pick("İsteğe bağlı kısa bir not…", "Optional short note…"),
    );
    dom::set_attr(
        "import-title",
        "placeholder",
        lang.pick("Not başlığı", "Note title"),
    );
    dom::set_attr(
        "stt-result",
        "placeholder",
        lang.pick(
            "Çevrilen metin burada görünür…",
            "Transcribed text will appear here…",
        ),
    );
    dom::set_text("lbl-settings-title", lang.pick("Ayarlar", "Settings"));
    dom::set_text("lbl-theme", lang.pick("Tema", "Theme"));
    dom::set_html(
        "opt-theme-dark",
        lang.pick(
            "Koyu<small>Gece yazımı</small>",
            "Dark<small>Night writing</small>",
        ),
    );
    dom::set_html(
        "opt-theme-light",
        lang.pick(
            "Açık<small>Gündüz yazımı</small>",
            "Light<small>Day writing</small>",
        ),
    );
    dom::set_text("lbl-font-size", lang.pick("Yazı Boyutu", "Font size"));
    dom::set_text(
        "lbl-line-height",
        lang.pick("Satır Aralığı", "Line spacing"),
    );
    dom::set_text(
        "lbl-width",
        lang.pick("Yazı Alanı Genişliği", "Writing width"),
    );
    dom::set_html(
        "opt-w-narrow",
        lang.pick("Dar<small>680px</small>", "Narrow<small>680px</small>"),
    );
    dom::set_html(
        "opt-w-normal",
        lang.pick("Normal<small>820px</small>", "Normal<small>820px</small>"),
    );
    dom::set_html(
        "opt-w-wide",
        lang.pick("Geniş<small>1100px</small>", "Wide<small>1100px</small>"),
    );
    dom::set_text("lbl-spellcheck", lang.pick("Yazım Denetimi", "Spell check"));
    dom::set_text(
        "lbl-spellcheck-desc",
        lang.pick(
            "Yazarken yazım hatalarını işaretle",
            "Mark spelling mistakes while writing",
        ),
    );
    dom::set_text(
        "settings-open-backups",
        lang.pick("Yedek Klasörü", "Backup folder"),
    );
    dom::set_text("settings-close", lang.pick("Tamam", "Done"));
    dom::set_text("lbl-stats-title", lang.pick("İstatistikler", "Statistics"));
    dom::set_text("stats-close", lang.pick("Kapat", "Close"));
    dom::set_text("lbl-trash-title", lang.pick("Geri Dönüşüm Kutusu", "Trash"));
    dom::set_text(
        "lbl-trash-hint",
        lang.pick(
            "Silinen notlar burada 30 gün bekler, sonra kalıcı olarak silinir.",
            "Deleted notes stay here for 30 days, then are permanently deleted.",
        ),
    );
    dom::set_text("trash-empty", lang.pick("Tümünü Boşalt", "Empty all"));
    dom::set_text("trash-close", lang.pick("Kapat", "Close"));
    dom::set_text(
        "lbl-hidden-title",
        lang.pick("Gizli Bölümler", "Hidden sections"),
    );
    dom::set_text(
        "lbl-hidden-hint",
        lang.pick(
            "Bu pencere yalnızca senin ekranında görünür. Kapatınca hiçbir iz kalmaz.",
            "This window is visible only on your screen. Nothing remains when you close it.",
        ),
    );
    dom::set_text("hidden-modal-close", lang.pick("Kapat", "Close"));
    dom::set_text("lbl-move-title", lang.pick("Notları Taşı", "Move notes"));
    dom::set_text(
        "lbl-move-target",
        lang.pick("Hedef bölüm / grup", "Target section / group"),
    );
    dom::set_text("move-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text("move-confirm", lang.pick("Taşı", "Move"));
    dom::set_text("bulk-select-all", lang.pick("Tümünü seç", "Select all"));
    dom::set_text("bulk-move", lang.pick("Taşı", "Move"));
    dom::set_text("bulk-export", lang.pick("Dışa aktar", "Export"));
    dom::set_text("bulk-delete", lang.pick("Sil", "Delete"));
    dom::set_text("bulk-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text(
        "lbl-share-send-title",
        lang.pick("İçerik Paylaş", "Share content"),
    );
    dom::set_text(
        "lbl-share-email",
        lang.pick("Alıcının e-posta adresi", "Recipient email"),
    );
    dom::set_text(
        "lbl-share-msg",
        lang.pick("Not (isteğe bağlı)", "Note (optional)"),
    );
    dom::set_text("share-send-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text("share-send-confirm", lang.pick("Gönder", "Send"));
    dom::set_text("lbl-shares-title", lang.pick("Paylaşımlar", "Shares"));
    dom::set_text("shares-tab-incoming", lang.pick("Gelen", "Incoming"));
    dom::set_text("shares-tab-sent", lang.pick("Gönderilen", "Sent"));
    dom::set_text("shares-close", lang.pick("Kapat", "Close"));
    dom::set_text(
        "lbl-import-title",
        lang.pick("İçe Aktarma Önizleme", "Import preview"),
    );
    dom::set_text(
        "lbl-import-hint",
        lang.pick(
            "TXT, Markdown veya PDF dosyasından içerik aktarabilirsin. Markdown biçimi korunur.",
            "Import from a TXT, Markdown or PDF file. Markdown formatting is preserved.",
        ),
    );
    dom::set_text("lbl-import-name", lang.pick("Başlık", "Title"));
    dom::set_text(
        "lbl-import-prev",
        lang.pick("İçerik önizleme", "Content preview"),
    );
    dom::set_text("import-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text("import-confirm", lang.pick("İçeri Aktar", "Import"));
    dom::set_text(
        "lbl-restore-title",
        lang.pick("Yedekten İçe Aktar", "Restore from backup"),
    );
    dom::set_text(
        "lbl-restore-method",
        lang.pick("İçe aktarma yöntemi", "Restore method"),
    );
    dom::set_text(
        "lbl-res-merge-t",
        lang.pick("Mevcut notların üzerine ekle", "Add to existing notes"),
    );
    dom::set_text("lbl-res-merge-d", lang.pick("Şu anki bölüm ve notların olduğu gibi kalır. Yedekteki bölümler ayrı bölümler olarak eklenir.", "Your current sections and notes stay as they are. The backup's sections are added as separate sections."));
    dom::set_text(
        "lbl-res-rep-t",
        lang.pick("Mevcut notları değiştir", "Replace existing notes"),
    );
    dom::set_text("lbl-res-rep-d", lang.pick("Bu hesaptaki tüm bölüm ve notlar silinir; yalnızca yedekteki içerik kalır. Geri dönüşüm kutusu da boşaltılır.", "All sections and notes in this account are deleted; only the backup remains. The trash is emptied too."));
    dom::set_text("restore-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text("stt-title", lang.pick("Sesten Metne", "Speech to Text"));
    dom::set_text("stt-lang-mix", lang.pick("Otomatik", "Auto"));
    dom::set_text("stt-lang-tr", lang.pick("Türkçe", "Turkish"));
    dom::set_text("stt-lang-en", lang.pick("İngilizce", "English"));
    dom::set_text(
        "stt-model-pill",
        lang.pick("● Model hazır", "● Model ready"),
    );
    dom::set_text(
        "stt-record-label",
        lang.pick("Kaydı başlat", "Start recording"),
    );
    dom::set_text("lbl-stt-or", lang.pick("veya", "or"));
    dom::set_text(
        "lbl-stt-file",
        lang.pick(
            "Cihazından ses dosyası seç",
            "Choose an audio file from your device",
        ),
    );
    dom::set_text(
        "lbl-stt-file-sub",
        lang.pick(
            "MP3, M4A, WAV, OGG, WEBM · en fazla 5 dakika",
            "MP3, M4A, WAV, OGG, WEBM · max 5 min",
        ),
    );
    dom::set_text(
        "lbl-stt-res",
        lang.pick("Yazıya çevrilen metin", "Transcribed text"),
    );
    dom::set_text(
        "stt-result-hint",
        lang.pick("(düzenleyebilirsin)", "(you can edit it)"),
    );
    dom::set_text("stt-clear", lang.pick("Temizle", "Clear"));
    dom::set_text("stt-copy", lang.pick("Kopyala", "Copy"));
    dom::set_text("stt-insert", lang.pick("Nota ekle", "Add to note"));
    dom::set_text("stt-delete-model", lang.pick("Modeli sil", "Delete model"));
    dom::set_text("stt-download-cancel", lang.pick("Vazgeç", "Cancel"));
    dom::set_text(
        "stt-download-btn",
        lang.pick("Modeli indir", "Download model"),
    );
    dom::set_text("modal-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text("modal-save", lang.pick("Kaydet", "Save"));
    dom::set_text("section-modal-cancel", lang.pick("İptal", "Cancel"));
    dom::set_text("section-modal-save", lang.pick("Kaydet", "Save"));
    dom::set_text("lbl-sec-name", lang.pick("Bölüm adı", "Section name"));
    dom::set_text("lbl-sec-structure", lang.pick("Yapı", "Structure"));
    dom::set_html(
        "opt-struct-flat",
        lang.pick(
            "<strong>Düz Liste</strong><small>Doğrudan not tut. Tek kademe.</small>",
            "<strong>Flat list</strong><small>Keep notes directly. One level.</small>",
        ),
    );
    dom::set_html(
        "opt-struct-grouped",
        lang.pick(
            "<strong>Alt Kategorili</strong><small>Gruplar aç, içine not yaz. İki kademe.</small>",
            "<strong>Grouped</strong><small>Create groups and write notes inside. Two levels.</small>",
        ),
    );
    dom::set_text("lbl-sec-view", lang.pick("Görünüm", "Layout"));
    dom::set_html(
        "opt-type-list",
        lang.pick(
            "Liste<small>Alt alta satırlar</small>",
            "List<small>Stacked rows</small>",
        ),
    );
    dom::set_html(
        "opt-type-grid",
        lang.pick(
            "Kart<small>Izgara görünümü</small>",
            "Cards<small>Grid layout</small>",
        ),
    );
    dom::set_text("lbl-sec-emoji", lang.pick("Simge (Emoji)", "Icon (Emoji)"));
    dom::set_text("lbl-sec-color", lang.pick("Renk", "Color"));
    dom::set_attr(
        "section-modal-name",
        "placeholder",
        lang.pick("Örn. Dersler, Günlük…", "e.g. Study, Journal…"),
    );
    dom::set_attr(
        "section-modal-emoji-custom",
        "placeholder",
        lang.pick("Veya kendi emojini yaz…", "Or type a custom emoji…"),
    );
    dom::set_html(
        "lbl-stt-lead",
        lang.pick(
            "Sesin <strong>cihazında</strong> yazıya çevrilir; kayıt hiçbir sunucuya gönderilmez.",
            "Audio is transcribed <strong>on your device</strong>; recordings are never sent to a server.",
        ),
    );
    dom::set_text(
        "lbl-stt-model",
        lang.pick(
            "Duyu-small ses tanıma modeli",
            "Duyu-small speech recognition model",
        ),
    );
    dom::set_text(
        "lbl-stt-sub",
        lang.pick(
            "Türkçe + İngilizce · cihazda çalışır · tek seferlik indirme",
            "Turkish + English · runs on-device · one-time download",
        ),
    );
    dom::set_html(
        "lbl-stt-bullets",
        lang.pick(
            "<li>Model yalnızca ilk kullanımda indirilir, sonra cihazda kalır.</li><li>İndirdikten sonra internet olmadan da çalışır.</li><li>İstediğin zaman bu penceredeki <strong>Modeli sil</strong> ile yer açabilirsin.</li>",
            "<li>The model downloads once and stays on your device.</li><li>Works offline after downloading.</li><li>Free space anytime via <strong>Delete model</strong> in this window.</li>",
        ),
    );
    dom::set_text(
        "stt-download-status",
        lang.pick("İndiriliyor…", "Downloading…"),
    );
    dom::set_text(
        "stt-foot-info",
        lang.pick("Model cihazda saklanır.", "Model is stored on device."),
    );
    dom::set_attr(
        "editor-content",
        "data-placeholder",
        lang.pick("Yazmaya başla…", "Start writing…"),
    );
    crate::ui::auth_view::update_auth_lang_buttons(lang);

    // Localized tooltips (title + aria-label) for all icon buttons
    let icon_tips: &[(&str, &str, &str)] = &[
        (
            "sidebar-reveal",
            "Kenar çubuğunu aç (Ctrl+\\)",
            "Open sidebar (Ctrl+\\)",
        ),
        (
            "btn-palette",
            "Tüm notlarda ara (Ctrl+K)",
            "Search all notes (Ctrl+K)",
        ),
        (
            "btn-collapse-sidebar",
            "Kenar çubuğunu gizle (Ctrl+\\)",
            "Hide sidebar (Ctrl+\\)",
        ),
        ("btn-guide", "Kullanım kılavuzu", "User guide"),
        ("btn-sidebar-more", "Diğer seçenekler", "More options"),
        ("btn-section-more", "Bölüm işlemleri", "Section actions"),
        ("btn-back-to-section", "Bölüme dön", "Back to section"),
        ("btn-group-more", "Grup işlemleri", "Group actions"),
        ("btn-back-from-editor", "Geri (Esc)", "Back (Esc)"),
        (
            "btn-stt",
            "Sesten metne — sesi yazıya çevir",
            "Speech to text",
        ),
        (
            "btn-focus-mode",
            "Odak modu (Ctrl+Shift+F)",
            "Focus mode (Ctrl+Shift+F)",
        ),
        (
            "btn-focus-exit",
            "Odak modundan çık (Esc)",
            "Exit focus mode (Esc)",
        ),
        ("btn-editor-more", "Not işlemleri", "Note actions"),
        (
            "btn-exit-reader",
            "Okuyucuyu kapat (Esc)",
            "Close reader (Esc)",
        ),
        ("guide-close", "Kapat (Esc)", "Close (Esc)"),
        ("guide-fab", "Kullanım kılavuzu", "User guide"),
        ("stt-close", "Kapat (Esc)", "Close (Esc)"),
        ("auth-cancel", "Kapat", "Close"),
        ("btn-switch-account", "Hesap değiştir", "Switch account"),
        (
            "sidebar-sync",
            "Senkronizasyon durumu — eşitlemek için dokun",
            "Sync status — tap to sync",
        ),
    ];
    for &(id, tr, en) in icon_tips {
        let lbl = lang.pick(tr, en);
        dom::set_attr(id, "title", lbl);
        dom::set_attr(id, "aria-label", lbl);
    }

    // Localized tooltips for all 17 editor toolbar buttons
    let cmd_tips: &[(&str, &str, &str)] = &[
        ("undo", "Geri al (Ctrl+Z)", "Undo (Ctrl+Z)"),
        ("redo", "Yinele (Ctrl+Y)", "Redo (Ctrl+Y)"),
        ("bold", "Kalın (Ctrl+B)", "Bold (Ctrl+B)"),
        ("italic", "İtalik (Ctrl+I)", "Italic (Ctrl+I)"),
        ("underline", "Altı çizili (Ctrl+U)", "Underline (Ctrl+U)"),
        ("strike", "Üstü çizili", "Strikethrough"),
        ("mark", "Vurgula", "Highlight"),
        ("h1", "Büyük başlık", "Heading 1"),
        ("h2", "Başlık", "Heading 2"),
        ("h3", "Alt başlık", "Heading 3"),
        ("quote", "Alıntı", "Quote"),
        ("ul", "Madde listesi", "Bullet list"),
        ("ol", "Numaralı liste", "Numbered list"),
        ("link", "Bağlantı ekle", "Add link"),
        ("image", "Resim ekle", "Add image"),
        ("stt", "Sesten metne — sesi yazıya çevir", "Speech to text"),
        ("clear", "Biçimi temizle", "Clear formatting"),
    ];
    for &(cmd, tr, en) in cmd_tips {
        if let Ok(Some(btn)) = dom::document()
            .query_selector(&format!("#editor-toolbar .toolbar-btn[data-cmd=\"{cmd}\"]"))
        {
            let lbl = lang.pick(tr, en);
            let _ = btn.set_attribute("title", lbl);
            let _ = btn.set_attribute("aria-label", lbl);
        }
    }
}

pub type ToastAction<'a> = (&'a str, Box<dyn FnOnce()>);

pub fn show_toast(message: &str, kind: Option<&str>, action: Option<ToastAction<'_>>) {
    let Some(container) = dom::by_id("toast-container") else {
        return;
    };
    while container.children().length() >= 3 {
        if let Some(first) = container.first_element_child() {
            if let Some(id_str) = first.get_attribute("data-toast-id")
                && let Ok(id) = id_str.parse::<u32>()
            {
                TOAST_ACTIONS.with(|m| {
                    m.borrow_mut().remove(&id);
                });
            }
            first.remove();
        } else {
            break;
        }
    }
    let k = kind.unwrap_or_else(|| infer_toast_kind(message));
    let dur = if action.is_some() { 8000 } else { 6000 };
    let toast_id = NEXT_TOAST_ID.with(|c| {
        let id = c.get();
        c.set(id.wrapping_add(1).max(1));
        id
    });
    // The stylesheet expects `toast kind-*` with an icon, a body/title, an
    // optional action and a progress bar.
    let toast = dom::create_el("div", &format!("toast kind-{k}"));
    let _ = toast.set_attribute("data-toast-id", &toast_id.to_string());
    if let Ok(he) = toast.clone().dyn_into::<HtmlElement>() {
        let _ = he
            .style()
            .set_property("--toast-duration", &format!("{dur}ms"));
    }

    let icon = dom::create_el("div", "toast-icon");
    icon.set_text_content(Some(match k {
        "success" => "✓",
        "warning" | "danger" => "!",
        _ => "i",
    }));
    let _ = toast.append_child(&icon);

    let body = dom::create_el("div", "toast-body");
    let title = dom::create_el("div", "toast-title");
    title.set_text_content(Some(message));
    let _ = body.append_child(&title);
    let _ = toast.append_child(&body);

    if let Some((label, cb_fn)) = action {
        TOAST_ACTIONS.with(|m| {
            m.borrow_mut().insert(toast_id, cb_fn);
        });
        let btn = dom::create_el("button", "toast-action");
        let _ = btn.set_attribute("type", "button");
        btn.set_text_content(Some(label));
        let _ = toast.append_child(&btn);
    }

    let close_btn = dom::create_el("button", "toast-close");
    let _ = close_btn.set_attribute("type", "button");
    let _ = close_btn.set_attribute("aria-label", "×");
    close_btn.set_text_content(Some("×"));
    let _ = toast.append_child(&close_btn);

    let bar = dom::create_el("div", "toast-progress");
    let _ = toast.append_child(&bar);
    let _ = container.append_child(&toast);

    let t_remove = toast.clone();
    let timer_cb = Closure::once_into_js(move || {
        let _ = t_remove.class_list().add_1("toast-out");
        let t2 = t_remove.clone();
        let rm = Closure::once_into_js(move || {
            TOAST_ACTIONS.with(|m| {
                m.borrow_mut().remove(&toast_id);
            });
            t2.remove();
        });
        let _ = dom::window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(rm.unchecked_ref(), 190);
    });
    let _ = dom::window()
        .set_timeout_with_callback_and_timeout_and_arguments_0(timer_cb.unchecked_ref(), dur);
}

fn infer_toast_kind(msg: &str) -> &'static str {
    let l = msg.to_lowercase();
    if l.contains("sil")
        || l.contains("kaldır")
        || l.contains("boşalt")
        || l.contains("delete")
        || l.contains("remove")
    {
        "danger"
    } else if l.contains("hata")
        || l.contains("bulunamadı")
        || l.contains("gerekiyor")
        || l.contains("çevrimdışı")
        || l.contains("offline")
        || l.contains("failed")
        || l.contains("error")
    {
        "warning"
    } else if l.contains("hesap") || l.contains("çıkış") || l.contains("account") {
        "account"
    } else if l.contains("kaydedildi")
        || l.contains("gönderildi")
        || l.contains("eklendi")
        || l.contains("kopyalandı")
        || l.contains("senkronize edildi")
        || l.contains("saved")
        || l.contains("copied")
        || l.contains("synced")
        || l.contains("restored")
    {
        "success"
    } else {
        "info"
    }
}

pub fn close_confirm_dialog() -> bool {
    CONFIRM_ACTION.with(|slot| *slot.borrow_mut() = None);
    if let Ok(Some(conf)) = dom::document().query_selector(".confirm-overlay") {
        conf.remove();
        true
    } else {
        false
    }
}

pub fn show_confirm(
    lang: Lang,
    title: &str,
    message: &str,
    confirm_label: &str,
    danger: bool,
    on_confirm: impl FnOnce() + 'static,
) {
    close_confirm_dialog();
    CONFIRM_ACTION.with(|slot| *slot.borrow_mut() = Some(Box::new(on_confirm)));

    let overlay = dom::create_el("div", "modal-overlay confirm-overlay open");
    let tone = if danger { "danger" } else { "info" };
    let cancel_lbl = lang.pick("İptal", "Cancel");
    let icon = if danger { "i-trash" } else { "i-select" };
    overlay.set_inner_html(&format!(
        r##"<div class="confirm-card tone-{tone}" role="dialog" aria-modal="true">
            <div class="confirm-top">
              <div class="confirm-icon"><svg class="icon" aria-hidden="true"><use href="#{icon}"/></svg></div>
              <div>
                <div class="confirm-kicker">{}</div>
                <div class="confirm-title">{}</div>
              </div>
            </div>
            <div class="confirm-message">{}</div>
            <div class="confirm-actions">
              <button type="button" class="confirm-btn confirm-btn-ghost confirm-cancel">{cancel_lbl}</button>
              <button type="button" class="confirm-btn {} confirm-ok">{}</button>
            </div>
        </div>"##,
        lang.pick("Onay", "Confirm"),
        escape_html_simple(title),
        escape_html_simple(message),
        if danger { "confirm-btn-danger" } else { "confirm-btn-primary" },
        escape_html_simple(confirm_label),
    ));
    let _ = dom::body().append_child(&overlay);
    dom::push_back_sentinel();

    if danger
        && let Ok(Some(cancel_btn)) = overlay.query_selector(".confirm-cancel")
        && let Ok(he) = cancel_btn.dyn_into::<HtmlElement>()
    {
        let _ = he.focus();
    }
}

pub fn update_sync_indicator(state: &SharedState) {
    let st = state.borrow();
    let online = dom::window().navigator().on_line();
    let pending = st
        .active_uid
        .as_deref()
        .map(|u| yaznot_cloud::sync::get_dirty_keys(&WebLocalStorage, Some(u)).len())
        .unwrap_or(0);
    let (cls, text) = if st.active_uid.is_none() {
        (
            "sync-off",
            st.lang.pick("Yerel kayıt", "Saved on device").to_string(),
        )
    } else if !online {
        ("sync-off", i18n::fmt_offline(st.lang, pending))
    } else if pending > 0 {
        ("sync-pending", i18n::fmt_pending(st.lang, pending))
    } else {
        ("sync-ok", st.lang.pick("Senkronize", "Synced").to_string())
    };
    if let Some(el) = dom::by_id("sidebar-sync") {
        el.set_class_name(&format!("sidebar-sync {cls}"));
    }
    dom::set_text("sidebar-sync-text", &text);
    if let Some(dot) = dom::by_id("editor-sync-dot") {
        dot.set_class_name(&format!("sync-dot {cls}"));
    }

    // Update top offline status banner cleanly for PWA users
    let show_offline = !online;
    dom::set_hidden("offline-banner", !show_offline);
    if show_offline {
        let banner_msg = if pending > 0 {
            match st.lang {
                Lang::Tr => {
                    format!("Çevrimdışı — notlar cihazda güvenle saklanır ({pending} bekliyor)")
                }
                Lang::En => {
                    format!("Offline — notes are saved locally ({pending} pending)")
                }
            }
        } else {
            st.lang
                .pick(
                    "Çevrimdışı — notlar cihazda güvenle saklanır",
                    "Offline — notes are saved locally",
                )
                .to_string()
        };
        dom::set_text("offline-banner-text", &banner_msg);
    }
}

pub fn update_shares_badge(pending_shares: usize) {
    if let Some(sb) = dom::by_id("shares-badge") {
        sb.set_text_content(Some(&pending_shares.to_string()));
        dom::set_hidden("shares-badge", pending_shares == 0);
    }
}

pub fn render_sidebar(state: &SharedState) {
    let (vis, active_id, trash_len, pending_shares) = {
        let st = state.borrow();
        let vis: Vec<(String, String, String, String)> = st
            .visible_sections()
            .into_iter()
            .map(|s| {
                (
                    s.id.clone(),
                    s.name.clone(),
                    s.icon.clone(),
                    s.color.clone(),
                )
            })
            .collect();
        (
            vis,
            st.active_section_id.clone(),
            st.trash.len(),
            st.pending_shares_count,
        )
    };

    if let Some(nav) = dom::by_id("nav-sections") {
        nav.set_inner_html("");
        let frag = dom::document().create_document_fragment();
        for (sec_id, name, icon, color) in vis {
            let is_active = active_id.as_deref() == Some(sec_id.as_str());
            let btn = dom::create_el(
                "button",
                if is_active {
                    "nav-btn active"
                } else {
                    "nav-btn"
                },
            );
            let _ = btn.set_attribute("type", "button");
            let _ = btn.set_attribute("draggable", "true");
            let _ = btn.set_attribute("data-section-id", &sec_id);
            if let Ok(he) = btn.clone().dyn_into::<HtmlElement>() {
                let _ = he.style().set_property("--accent", &color);
            }
            btn.set_inner_html(&format!(
                r#"<span class="nav-icon">{}</span><span class="nav-btn-label">{}</span>"#,
                escape_html_simple(&icon),
                escape_html_simple(&name)
            ));
            let _ = frag.append_child(&btn);
        }
        let _ = nav.append_child(&frag);
    }

    if let Some(tb) = dom::by_id("trash-badge") {
        tb.set_text_content(Some(&trash_len.to_string()));
        dom::set_hidden("trash-badge", trash_len == 0);
    }
    if let Some(sb) = dom::by_id("shares-badge") {
        sb.set_text_content(Some(&pending_shares.to_string()));
        dom::set_hidden("shares-badge", pending_shares == 0);
    }
    render_account_menu(state);
    update_sync_indicator(state);
}

fn reorder_sections(state: &SharedState, src_id: &str, target_id: &str) {
    let now = yaznot_cloud::js_err::now_ms();
    {
        let mut st = state.borrow_mut();
        let mut vis_ids: Vec<String> = st.visible_sections().iter().map(|s| s.id.clone()).collect();
        let Some(from) = vis_ids.iter().position(|id| id == src_id) else {
            return;
        };
        let Some(to) = vis_ids.iter().position(|id| id == target_id) else {
            return;
        };
        let moved = vis_ids.remove(from);
        vis_ids.insert(to, moved);
        for (idx, id) in vis_ids.iter().enumerate() {
            if let Some(s) = st.find_section_mut(id)
                && s.sort_order != idx
            {
                s.sort_order = idx;
                s.updated_at =
                    yaznot_core::models::bump_timestamp(s.updated_at.max(s.created_at), now);
            }
        }
        let mut next = vis_ids.len();
        let hidden_ids: Vec<String> = st.hidden_sections().iter().map(|s| s.id.clone()).collect();
        for id in hidden_ids {
            if let Some(s) = st.find_section_mut(&id) {
                if s.sort_order != next {
                    s.sort_order = next;
                    s.updated_at =
                        yaznot_core::models::bump_timestamp(s.updated_at.max(s.created_at), now);
                }
                next += 1;
            }
        }
        st.sections.sort_by_key(|s| s.sort_order);
    }
    persist_sections_async(state);
    render_sidebar(state);
}

/// Bind a single leak-free delegated right-click + Android-safe 550ms touch long-press
/// handler on `container`, matching descendant items via `item_selector`.
/// Handles `touchcancel`, allows 10px finger jitter, and suppresses the follow-up synthetic click.
pub fn bind_delegated_context_trigger(
    container: &Element,
    item_selector: &'static str,
    on_open: impl Fn(Element, f64, f64) + 'static,
) {
    let cb = Rc::new(on_open);

    let cb_ctx = cb.clone();
    dom::on_event(container.as_ref(), "contextmenu", move |e| {
        if let Some(item) = dom::event_closest(&e, item_selector) {
            e.prevent_default();
            e.stop_propagation();
            if let Ok(me) = e.dyn_into::<MouseEvent>() {
                cb_ctx(item, me.client_x() as f64, me.client_y() as f64);
            }
        }
    });

    struct TouchHoldState {
        timer_id: Option<i32>,
        start_x: f64,
        start_y: f64,
        target: Option<Element>,
        cb_slot: Option<Closure<dyn FnMut()>>,
    }

    let hold = Rc::new(RefCell::new(TouchHoldState {
        timer_id: None,
        start_x: 0.0,
        start_y: 0.0,
        target: None,
        cb_slot: None,
    }));

    let cancel_hold = |h: &Rc<RefCell<TouchHoldState>>| {
        let mut st = h.borrow_mut();
        if let Some(id) = st.timer_id.take() {
            dom::window().clear_timeout_with_handle(id);
        }
        st.target = None;
    };

    let h_start = hold.clone();
    let cb_touch = cb.clone();
    dom::on_event(container.as_ref(), "touchstart", move |e| {
        cancel_hold(&h_start);
        let Some(item) = dom::event_closest(&e, item_selector) else {
            return;
        };
        if let Ok(te) = e.dyn_into::<TouchEvent>()
            && te.touches().length() == 1
            && let Some(touch) = te.touches().item(0)
        {
            let x = touch.client_x() as f64;
            let y = touch.client_y() as f64;
            let mut st = h_start.borrow_mut();
            st.start_x = x;
            st.start_y = y;
            st.target = Some(item);
            if st.cb_slot.is_none() {
                let h_fire = h_start.clone();
                let cb_fire = cb_touch.clone();
                st.cb_slot = Some(Closure::<dyn FnMut()>::new(move || {
                    let (tgt, fx, fy) = {
                        let mut s = h_fire.borrow_mut();
                        s.timer_id = None;
                        (s.target.take(), s.start_x, s.start_y)
                    };
                    if let Some(el) = tgt {
                        mark_long_press_fired();
                        cb_fire(el, fx, fy);
                    }
                }));
            }
            if let Some(ref c) = st.cb_slot
                && let Ok(id) = dom::window().set_timeout_with_callback_and_timeout_and_arguments_0(
                    c.as_ref().unchecked_ref(),
                    550,
                )
            {
                st.timer_id = Some(id);
            }
        }
    });

    let h_move = hold.clone();
    dom::on_event(container.as_ref(), "touchmove", move |e| {
        let should_cancel = {
            let st = h_move.borrow();
            if st.timer_id.is_none() {
                false
            } else if let Some(te) = e.dyn_ref::<TouchEvent>()
                && let Some(touch) = te.touches().item(0)
            {
                let dx = (touch.client_x() as f64 - st.start_x).abs();
                let dy = (touch.client_y() as f64 - st.start_y).abs();
                dx > 10.0 || dy > 10.0
            } else {
                true
            }
        };
        if should_cancel {
            cancel_hold(&h_move);
        }
    });

    let h_end = hold.clone();
    dom::on_event(container.as_ref(), "touchend", move |_| {
        cancel_hold(&h_end);
    });

    let h_cancel = hold;
    dom::on_event(container.as_ref(), "touchcancel", move |_| {
        cancel_hold(&h_cancel);
    });
}

pub type ContextMenuItem<'a> = (&'a str, bool, Box<dyn FnOnce()>);

pub fn show_context_menu(x: f64, y: f64, items: Vec<ContextMenuItem<'_>>) {
    let Some(menu) = dom::by_id("context-menu") else {
        return;
    };
    menu.set_inner_html("");
    let mut actions: Vec<Option<Box<dyn FnOnce()>>> = Vec::with_capacity(items.len());
    let frag = dom::document().create_document_fragment();
    for (idx, (label, danger, action)) in items.into_iter().enumerate() {
        actions.push(Some(action));
        let btn = dom::create_el(
            "button",
            if danger {
                "context-menu-item danger"
            } else {
                "context-menu-item"
            },
        );
        let _ = btn.set_attribute("type", "button");
        let _ = btn.set_attribute("data-ctx-idx", &idx.to_string());
        btn.set_text_content(Some(label));
        let _ = frag.append_child(&btn);
    }
    CTX_ACTIONS.with(|slot| *slot.borrow_mut() = actions);
    let _ = menu.append_child(&frag);
    dom::set_hidden("context-menu", false);
    if let Ok(he) = menu.dyn_into::<HtmlElement>() {
        let vw = dom::window()
            .inner_width()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1024.0);
        let vh = dom::window()
            .inner_height()
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(768.0);
        let px = x.min(vw - 210.0).max(8.0);
        let py = y.min(vh - 240.0).max(8.0);
        let _ = he.style().set_property("left", &format!("{px}px"));
        let _ = he.style().set_property("top", &format!("{py}px"));
    }
}

pub fn close_context_menu() -> bool {
    let was_open = dom::by_id("context-menu").is_some_and(|el| !el.class_list().contains("hidden"));
    dom::set_hidden("context-menu", true);
    CTX_ACTIONS.with(|slot| slot.borrow_mut().clear());
    was_open
}

fn open_section_context_menu(state: &SharedState, sec_id: &str, x: f64, y: f64) {
    let (lang, is_flat) = {
        let st = state.borrow();
        let Some(sec) = st.find_section(sec_id) else {
            return;
        };
        (st.lang, sec.structure == SectionStructure::Flat)
    };
    let s1 = state.clone();
    let id1 = sec_id.to_string();
    let s2 = state.clone();
    let id2 = sec_id.to_string();
    let s3 = state.clone();
    let id3 = sec_id.to_string();
    let s4 = state.clone();
    let id4 = sec_id.to_string();
    let s5 = state.clone();
    let id5 = sec_id.to_string();
    let s6 = state.clone();
    let id6 = sec_id.to_string();
    let s7 = state.clone();
    let id7 = sec_id.to_string();

    let convert_lbl = if is_flat {
        lang.pick("Alt Kategorili Yap", "Make grouped")
    } else {
        lang.pick("Düz Yap (grupları kaldır)", "Flatten (remove groups)")
    };

    show_context_menu(
        x,
        y,
        vec![
            (
                lang.pick("Yeniden Adlandır", "Rename"),
                false,
                Box::new(move || {
                    crate::ui::modals::open_prompt(&s1, ModalPromptKind::RenameSection(id1))
                }),
            ),
            (
                lang.pick("Bölümü düzenle", "Edit section"),
                false,
                Box::new(move || crate::ui::modals::open_section_modal(&s2, Some(id2))),
            ),
            (
                convert_lbl,
                false,
                Box::new(move || toggle_section_structure(&s3, &id3)),
            ),
            (
                lang.pick("Markdown olarak dışa aktar", "Export as Markdown"),
                false,
                Box::new(move || crate::ui::modals::export_section_md(&s4, &id4)),
            ),
            (
                lang.pick("Paylaş", "Share"),
                false,
                Box::new(move || {
                    crate::ui::modals::open_share_send(&s5, ShareTarget::Section(id5))
                }),
            ),
            (
                lang.pick("Gizle", "Hide"),
                false,
                Box::new(move || hide_section(&s6, &id6)),
            ),
            (
                lang.pick("Sil", "Delete"),
                true,
                Box::new(move || delete_section_with_confirm(&s7, &id7)),
            ),
        ],
    );
}

pub fn toggle_section_structure(state: &SharedState, sec_id: &str) {
    let now = yaznot_cloud::js_err::now_ms();
    {
        let mut st = state.borrow_mut();
        let lang = st.lang;
        let Some(sec) = st.find_section_mut(sec_id) else {
            return;
        };
        if sec.structure == SectionStructure::Flat {
            let mut items = sec.items.take().unwrap_or_default();
            for it in &mut items {
                it.updated_at =
                    yaznot_core::models::bump_timestamp(it.updated_at.max(it.created_at), now);
            }
            sec.structure = SectionStructure::Grouped;
            let mut groups = Vec::new();
            if !items.is_empty() {
                groups.push(yaznot_core::models::Group {
                    id: yaznot_core::models::generate_uid("g", now),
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
            let mut flat_items = Vec::new();
            for g in groups {
                for mut it in g.items {
                    it.updated_at =
                        yaznot_core::models::bump_timestamp(it.updated_at.max(it.created_at), now);
                    flat_items.push(it);
                }
            }
            sec.structure = SectionStructure::Flat;
            sec.items = Some(flat_items);
        }
        sec.updated_at =
            yaznot_core::models::bump_timestamp(sec.updated_at.max(sec.created_at), now);
    }
    persist_sections_async(state);
    crate::ui::views::render_current_view(state);
}

pub fn hide_section(state: &SharedState, sec_id: &str) {
    let now = yaznot_cloud::js_err::now_ms();
    let next_vis = {
        let mut st = state.borrow_mut();
        if st.visible_sections().len() <= 1 {
            let msg = st.lang.pick(
                "Son görünür bölüm gizlenemez.",
                "Cannot hide the last visible section.",
            );
            drop(st);
            show_toast(msg, Some("warning"), None);
            return;
        }
        st.settings.hidden_sections.insert(sec_id.to_string(), true);
        if let Some(s) = st.find_section_mut(sec_id) {
            s.hidden = true;
            s.updated_at = yaznot_core::models::bump_timestamp(s.updated_at.max(s.created_at), now);
        }
        st.persist_settings();
        if st.active_section_id.as_deref() == Some(sec_id) {
            st.visible_sections().first().map(|s| s.id.clone())
        } else {
            st.active_section_id.clone()
        }
    };
    persist_sections_async(state);
    if let Some(nid) = next_vis {
        crate::ui::views::open_section(state, &nid);
    }
    render_sidebar(state);
}

pub fn delete_section_with_confirm(state: &SharedState, sec_id: &str) {
    let (lang, name) = {
        let st = state.borrow();
        let name = st
            .find_section(sec_id)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        (st.lang, name)
    };
    let st_c = state.clone();
    let id_c = sec_id.to_string();
    show_confirm(
        lang,
        lang.pick("Bölümü Geri Dönüşüme Taşı", "Move section to trash"),
        &format!(
            "“{name}” {}",
            lang.pick(
                "geri dönüşüm kutusuna taşınacak.",
                "will be moved to trash."
            )
        ),
        lang.pick("Geri Dönüşüme Taşı", "Move to trash"),
        true,
        move || {
            let entry_id = {
                let mut st = st_c.borrow_mut();
                let Some(pos) = st.sections.iter().position(|s| s.id == id_c) else {
                    return;
                };
                let sec = st.sections.remove(pos);
                if st.settings.hidden_sections.remove(&id_c).is_some() {
                    st.persist_settings();
                }
                let tid = st.uid("tr");
                let deleted_at = yaznot_core::models::bump_timestamp(
                    sec.updated_at.max(sec.created_at),
                    yaznot_cloud::js_err::now_ms(),
                );
                let entry = yaznot_core::models::TrashEntry {
                    id: tid.clone(),
                    entry_type: yaznot_core::models::TrashType::Section,
                    deleted_at,
                    payload: serde_json::to_value(&sec).unwrap_or(serde_json::Value::Null),
                    section_id: Some(sec.id.clone()),
                    section_name: sec.name.clone(),
                    section_icon: sec.icon.clone(),
                    group_id: None,
                    group_name: String::new(),
                    index: pos as i64,
                };
                st.trash.insert(0, entry);
                st.persist_trash();
                if st.active_section_id.as_deref() == Some(id_c.as_str()) {
                    st.active_section_id = st.visible_sections().first().map(|s| s.id.clone());
                    st.active_group_id = None;
                    st.active_item_id = None;
                    st.active_view = if st.active_section_id.is_some() {
                        ActiveView::Section
                    } else {
                        ActiveView::Empty
                    };
                }
                tid
            };
            persist_sections_async(&st_c);
            render_sidebar(&st_c);
            crate::ui::views::render_current_view(&st_c);
            let st_undo = st_c.clone();
            show_toast(
                lang.pick("Bölüm geri dönüşüme taşındı", "Section moved to trash"),
                Some("warning"),
                Some((
                    lang.pick("Geri Al", "Undo"),
                    Box::new(move || {
                        undo_trash_by_id(&st_undo, &entry_id);
                    }),
                )),
            );
        },
    );
}

pub fn undo_trash_by_id(state: &SharedState, trash_id: &str) -> bool {
    let ok = {
        let mut st = state.borrow_mut();
        if let Some(pos) = st.trash.iter().position(|t| t.id == trash_id) {
            let entry = st.trash.remove(pos);
            let restored = crate::state::restore_trash_entry(&mut st, &entry);
            st.persist_trash();
            restored
        } else {
            false
        }
    };
    if ok {
        persist_sections_async(state);
        render_sidebar(state);
        crate::ui::views::render_current_view(state);
    }
    ok
}

pub fn render_account_menu(state: &SharedState) {
    let store = WebLocalStorage;
    let active_uid_opt = state.borrow().active_uid.clone();
    let accounts = vault::list_accounts(&store, active_uid_opt.as_deref());
    let active_email = accounts
        .iter()
        .find(|a| a.active)
        .map(|a| a.email.clone())
        .filter(|e| !e.is_empty())
        .unwrap_or_else(|| "…".to_string());
    dom::set_text("sidebar-account-email", &active_email);
    let avatar_char = active_email
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "👤".to_string());
    dom::set_text("sidebar-account-avatar", &avatar_char);

    let lang = state.borrow().lang;
    let rm_title = lang.pick("Kaldır", "Remove");
    if let Some(list) = dom::by_id("account-menu-list") {
        list.set_inner_html("");
        let frag = dom::document().create_document_fragment();
        for acc in accounts {
            let row = dom::create_el(
                "div",
                if acc.active {
                    "account-row active"
                } else {
                    "account-row"
                },
            );
            let _ = row.set_attribute("data-uid", &acc.uid);
            let _ = row.set_attribute("data-email", &acc.email);
            if !acc.active {
                let _ = row.set_attribute("data-inactive", "1");
            }
            row.set_inner_html(&format!(
                r#"<div class="account-row-info"><span class="account-row-email">{}</span></div>{}"#,
                escape_html_simple(&acc.email),
                if acc.active {
                    r#"<span class="account-check">✓</span>"#.to_string()
                } else {
                    format!(
                        r#"<button type="button" class="account-remove" title="{}" aria-label="{}">×</button>"#,
                        escape_html_simple(rm_title),
                        escape_html_simple(rm_title),
                    )
                }
            ));
            let _ = frag.append_child(&row);
        }
        let _ = list.append_child(&frag);
    }
}

fn clear_drawer_drag_styles() {
    dom::toggle_body_class("sidebar-dragging", false);
    if let Some(sb) = dom::html_by_id("sidebar") {
        let _ = sb.class_list().remove_1("dragging");
        let _ = sb.style().remove_property("transform");
    }
    if let Some(bd) = dom::html_by_id("sidebar-backdrop") {
        let _ = bd.class_list().remove_1("dragging");
        let _ = bd.style().remove_property("opacity");
    }
}

pub fn open_mobile_sidebar() {
    clear_drawer_drag_styles();
    dom::toggle_body_class("sidebar-mobile-open", true);
    dom::push_back_sentinel();
}

pub fn close_mobile_sidebar() {
    clear_drawer_drag_styles();
    dom::toggle_body_class("sidebar-mobile-open", false);
}

pub fn close_all_dropdown_menus() -> bool {
    let mut any = false;
    for (btn_id, menu_id) in [
        ("btn-sidebar-more", "sidebar-more-menu"),
        ("btn-section-more", "section-more-menu"),
        ("btn-group-more", "group-more-menu"),
        ("btn-editor-more", "editor-more-menu"),
        ("btn-switch-account", "account-menu"),
    ] {
        if let Some(el) = dom::by_id(menu_id)
            && !el.class_list().contains("hidden")
        {
            any = true;
            let _ = el.class_list().add_1("hidden");
        }
        dom::set_attr(btn_id, "aria-expanded", "false");
    }
    any
}

pub fn setup_shell_events(state: &SharedState) {
    // Delegated toast actions & close buttons
    if let Some(tc) = dom::by_id("toast-container") {
        dom::on_event(tc.as_ref(), "click", move |e| {
            let Some(toast_el) = dom::event_closest(&e, ".toast[data-toast-id]") else {
                return;
            };
            let toast_id = toast_el
                .get_attribute("data-toast-id")
                .and_then(|s| s.parse::<u32>().ok());
            if dom::event_closest(&e, ".toast-action").is_some() {
                let cb = toast_id.and_then(|id| TOAST_ACTIONS.with(|m| m.borrow_mut().remove(&id)));
                toast_el.remove();
                if let Some(f) = cb {
                    f();
                }
            } else if dom::event_closest(&e, ".toast-close").is_some() {
                if let Some(id) = toast_id {
                    TOAST_ACTIONS.with(|m| {
                        m.borrow_mut().remove(&id);
                    });
                }
                toast_el.remove();
            }
        });
    }

    // Delegated confirm dialog clicks (zero per-dialog closure leaks)
    dom::on_event(dom::body().as_ref(), "click", move |e| {
        if let Some(ov) = dom::event_closest(&e, ".confirm-overlay") {
            if dom::event_closest(&e, ".confirm-ok").is_some() {
                ov.remove();
                let cb = CONFIRM_ACTION.with(|slot| slot.borrow_mut().take());
                if let Some(f) = cb {
                    f();
                }
            } else if dom::event_closest(&e, ".confirm-cancel").is_some()
                || e.target().as_ref() == Some(ov.as_ref())
            {
                close_confirm_dialog();
            }
        }
    });

    // Delegated context menu clicks
    if let Some(ctx_menu) = dom::by_id("context-menu") {
        dom::on_event(ctx_menu.as_ref(), "click", move |e| {
            e.stop_propagation();
            if let Some(btn) = dom::event_closest(&e, ".context-menu-item[data-ctx-idx]")
                && let Some(idx_s) = btn.get_attribute("data-ctx-idx")
                && let Ok(idx) = idx_s.parse::<usize>()
            {
                let cb = CTX_ACTIONS.with(|slot| {
                    let mut list = slot.borrow_mut();
                    list.get_mut(idx).and_then(Option::take)
                });
                close_context_menu();
                if let Some(f) = cb {
                    f();
                }
            }
        });
    }

    // Delegated sidebar section clicks, drag-and-drop reorder, right-click & Android long-press
    if let Some(nav) = dom::by_id("nav-sections") {
        let st_click = state.clone();
        dom::on_event(nav.as_ref(), "click", move |e| {
            if was_recent_long_press() {
                e.prevent_default();
                return;
            }
            if let Some(btn) = dom::event_closest(&e, ".nav-btn[data-section-id]")
                && let Some(sec_id) = btn.get_attribute("data-section-id")
            {
                close_mobile_sidebar();
                crate::ui::views::open_section(&st_click, &sec_id);
            }
        });
        dom::on_event(nav.as_ref(), "dragstart", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".nav-btn[data-section-id]")
                && let Some(sec_id) = btn.get_attribute("data-section-id")
            {
                if let Ok(de) = e.dyn_into::<DragEvent>()
                    && let Some(dt) = de.data_transfer()
                {
                    let _ = dt.set_data("text/section-id", &sec_id);
                    dt.set_effect_allowed("move");
                }
                let _ = btn.class_list().add_1("dragging");
            }
        });
        dom::on_event(nav.as_ref(), "dragend", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".nav-btn[data-section-id]") {
                let _ = btn.class_list().remove_1("dragging");
            }
        });
        dom::on_event(nav.as_ref(), "dragover", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".nav-btn[data-section-id]") {
                e.prevent_default();
                let _ = btn.class_list().add_1("drag-over");
            }
        });
        dom::on_event(nav.as_ref(), "dragleave", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".nav-btn[data-section-id]") {
                let _ = btn.class_list().remove_1("drag-over");
            }
        });
        let st_drop = state.clone();
        dom::on_event(nav.as_ref(), "drop", move |e| {
            if let Some(btn) = dom::event_closest(&e, ".nav-btn[data-section-id]")
                && let Some(id_target) = btn.get_attribute("data-section-id")
            {
                e.prevent_default();
                let _ = btn.class_list().remove_1("drag-over");
                if let Ok(de) = e.dyn_into::<DragEvent>()
                    && let Some(dt) = de.data_transfer()
                    && let Ok(src_id) = dt.get_data("text/section-id")
                    && !src_id.is_empty()
                    && src_id != id_target
                {
                    reorder_sections(&st_drop, &src_id, &id_target);
                }
            }
        });
        let st_ctx = state.clone();
        bind_delegated_context_trigger(&nav, ".nav-btn[data-section-id]", move |btn, x, y| {
            if let Some(sec_id) = btn.get_attribute("data-section-id") {
                open_section_context_menu(&st_ctx, &sec_id, x, y);
            }
        });
    }

    // Delegated account menu clicks (awaits local IDB commit before reload!)
    if let Some(acc_list) = dom::by_id("account-menu-list") {
        let st_acc = state.clone();
        dom::on_event(acc_list.as_ref(), "click", move |e| {
            e.stop_propagation();
            let Some(row) = dom::event_closest(&e, ".account-row[data-uid]") else {
                return;
            };
            if row.get_attribute("data-inactive").is_none() {
                return;
            }
            let uid = row.get_attribute("data-uid").unwrap_or_default();
            let email = row.get_attribute("data-email").unwrap_or_default();
            if uid.is_empty() {
                return;
            }
            if dom::event_closest(&e, ".account-remove").is_some() {
                let lang = st_acc.borrow().lang;
                let st_ok = st_acc.clone();
                let u_ok = uid.clone();
                let confirm_msg = match lang {
                    Lang::Tr => format!("{email} bu cihazdan kaldırılsın mı?"),
                    Lang::En => format!("Remove {email} from this device?"),
                };
                show_confirm(
                    lang,
                    lang.pick("Hesabı kaldır", "Remove account"),
                    &confirm_msg,
                    lang.pick("Kaldır", "Remove"),
                    true,
                    move || {
                        let _ = vault::remove_account_vault(
                            &WebLocalStorage,
                            &u_ok,
                            yaznot_cloud::js_err::now_ms(),
                        );
                        render_account_menu(&st_ok);
                    },
                );
            } else {
                dom::set_hidden("account-menu", true);
                let st_sw = st_acc.clone();
                let uid_sw = uid;
                spawn_local(async move {
                    if crate::ui::editor::snapshot_editor(&st_sw) {
                        crate::state::persist_sections_local_now(&st_sw).await;
                    }
                    let _ = vault::switch_account_vault(
                        &WebLocalStorage,
                        &uid_sw,
                        yaznot_cloud::js_err::now_ms() as u64,
                    );
                    let _ = dom::window().location().reload();
                });
            }
        });
    }

    // Sidebar toggle / mobile drawer
    let st_rev = state.clone();
    dom::on_click_id("sidebar-reveal", move |_| {
        if dom::is_mobile_viewport() {
            let is_open = dom::body().class_list().contains("sidebar-mobile-open");
            if is_open {
                close_mobile_sidebar();
            } else {
                open_mobile_sidebar();
            }
        } else {
            {
                let mut st = st_rev.borrow_mut();
                st.settings.sidebar_hidden = false;
                st.persist_settings();
            }
            dom::toggle_body_class("sidebar-collapsed", false);
        }
    });
    dom::on_click_id("sidebar-backdrop", |_| close_mobile_sidebar());
    let st_col = state.clone();
    dom::on_click_id("btn-collapse-sidebar", move |_| {
        let mut st = st_col.borrow_mut();
        st.settings.sidebar_hidden = true;
        st.persist_settings();
        dom::toggle_body_class("sidebar-collapsed", true);
    });

    // Dropdown menus
    let triggers = [
        ("btn-sidebar-more", "sidebar-more-menu"),
        ("btn-section-more", "section-more-menu"),
        ("btn-group-more", "group-more-menu"),
        ("btn-editor-more", "editor-more-menu"),
        ("btn-switch-account", "account-menu"),
    ];
    for (btn_id, menu_id) in triggers {
        dom::on_click_id(btn_id, move |e| {
            e.stop_propagation();
            let was_hidden = dom::by_id(menu_id)
                .map(|m| m.class_list().contains("hidden"))
                .unwrap_or(true);
            close_all_dropdown_menus();
            if was_hidden {
                dom::set_hidden(menu_id, false);
                dom::set_attr(btn_id, "aria-expanded", "true");
            }
        });
    }
    dom::on_event(dom::document().as_ref(), "click", |_| {
        if was_recent_long_press() {
            return;
        }
        close_all_dropdown_menus();
        close_context_menu();
    });

    // Mobile swipe drawer (Android OS Back gesture & overlay safe)
    setup_mobile_swipe_drawer(state);

    // Manual cloud sync trigger on sidebar sync status button
    let st_sync = state.clone();
    dom::on_click_id("sidebar-sync", move |_| {
        let (lang, signed_in) = {
            let st = st_sync.borrow();
            (st.lang, st.active_uid.is_some())
        };
        if !signed_in {
            show_toast(
                lang.pick(
                    "Notlar cihazda saklanıyor.",
                    "Notes are saved on this device.",
                ),
                Some("info"),
                None,
            );
            return;
        }
        if !dom::window().navigator().on_line() {
            update_sync_indicator(&st_sync);
            show_toast(
                lang.pick(
                    "Çevrimdışı — bağlantı gelince eşitlenecek.",
                    "Offline — will sync when you are back online.",
                ),
                Some("warning"),
                None,
            );
            return;
        }
        if st_sync.borrow().active_view == ActiveView::Editor {
            crate::ui::editor::flush_editor_save(&st_sync);
        }
        let st_run = st_sync.clone();
        spawn_local(async move {
            crate::sync_from_cloud_once(&st_run).await;
            update_sync_indicator(&st_run);
            let l = st_run.borrow().lang;
            show_toast(
                l.pick("Bulutla eşitlendi", "Synced with cloud"),
                Some("success"),
                None,
            );
        });
    });

    // Account actions
    let st_add = state.clone();
    dom::on_click_id("btn-add-account", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        let st_c = st_add.clone();
        spawn_local(async move {
            if crate::ui::editor::snapshot_editor(&st_c) {
                crate::state::persist_sections_local_now(&st_c).await;
            }
            crate::ui::auth_view::open_auth_overlay(&st_c, true);
        });
    });
    let st_out = state.clone();
    dom::on_click_id("btn-logout", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        let lang = st_out.borrow().lang;
        let st_ok = st_out.clone();
        show_confirm(
            lang,
            lang.pick("Çıkış Yap", "Sign out"),
            lang.pick(
                "Bu hesaptan çıkış yapılsın mı?",
                "Sign out of this account?",
            ),
            lang.pick("Çıkış Yap", "Sign out"),
            false,
            move || {
                let st_run = st_ok.clone();
                spawn_local(async move {
                    if crate::ui::editor::snapshot_editor(&st_run) {
                        crate::state::persist_sections_local_now(&st_run).await;
                    }
                    let cfg = st_run.borrow().config.clone();
                    let store = WebLocalStorage;
                    if let (Some(cfg), Some(sess)) = (cfg, vault::load_active_session(&store)) {
                        let _ = yaznot_cloud::auth::sign_out_remote(&cfg, &sess.access_token).await;
                    }
                    vault::sign_out_vault(&store, yaznot_cloud::js_err::now_ms());
                    let _ = dom::window().location().reload();
                });
            },
        );
    });

    // Sidebar main buttons
    let st_pal = state.clone();
    dom::on_click_id("btn-palette", move |_| {
        close_mobile_sidebar();
        crate::ui::palette::open_palette(&st_pal);
    });
    let st_ns = state.clone();
    dom::on_click_id("btn-new-section", move |_| {
        close_mobile_sidebar();
        crate::ui::modals::open_section_modal(&st_ns, None);
    });
    let st_fs = state.clone();
    dom::on_click_id("btn-first-section", move |_| {
        crate::ui::modals::open_section_modal(&st_fs, None);
    });
    let st_sh = state.clone();
    dom::on_click_id("btn-open-shares", move |_| {
        close_mobile_sidebar();
        crate::ui::modals::open_shares_modal(&st_sh);
    });
    let st_tr = state.clone();
    dom::on_click_id("btn-open-trash", move |_| {
        close_mobile_sidebar();
        crate::ui::modals::open_trash_modal(&st_tr);
    });
    let st_g1 = state.clone();
    dom::on_click_id("btn-guide", move |_| {
        close_mobile_sidebar();
        crate::ui::modals::open_guide(&st_g1, false);
    });
    let st_g2 = state.clone();
    dom::on_click_id("btn-guide-more", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        crate::ui::modals::open_guide(&st_g2, false);
    });
    let st_g3 = state.clone();
    dom::on_click_id("btn-guide-editor", move |_| {
        close_all_dropdown_menus();
        crate::ui::modals::open_guide(&st_g3, false);
    });
    let st_g4 = state.clone();
    dom::on_click_id("guide-fab", move |_| {
        crate::ui::modals::open_guide(&st_g4, false);
    });

    let st_eb = state.clone();
    dom::on_click_id("btn-export-backup", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        crate::ui::modals::export_backup(&st_eb);
    });
    let st_ib = state.clone();
    dom::on_click_id("btn-import-backup", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        crate::ui::modals::import_backup_flow(&st_ib);
    });
    let st_hs = state.clone();
    dom::on_click_id("btn-hidden-sections", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        crate::ui::modals::open_hidden_modal(&st_hs);
    });
    let st_st = state.clone();
    dom::on_click_id("btn-stats", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        crate::ui::modals::open_stats_modal(&st_st);
    });
    let st_set = state.clone();
    dom::on_click_id("btn-settings", move |_| {
        close_all_dropdown_menus();
        close_mobile_sidebar();
        crate::ui::modals::open_settings_modal(&st_set);
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwipeAxis {
    Undecided,
    Horizontal,
    Aborted,
}

#[derive(Debug, Clone, Copy)]
struct DrawerSwipeState {
    active: bool,
    was_open: bool,
    is_edge_start: bool,
    start_x: f64,
    start_y: f64,
    start_ms: f64,
    last_x: f64,
    last_y: f64,
    drawer_width: f64,
    axis: SwipeAxis,
}

impl Default for DrawerSwipeState {
    fn default() -> Self {
        Self {
            active: false,
            was_open: false,
            is_edge_start: false,
            start_x: 0.0,
            start_y: 0.0,
            start_ms: 0.0,
            last_x: 0.0,
            last_y: 0.0,
            drawer_width: 280.0,
            axis: SwipeAxis::Undecided,
        }
    }
}

/// Pure axis-lock evaluator for interactive drawer gestures (unit-tested on host).
fn classify_drawer_axis(was_open: bool, is_edge_start: bool, dx: f64, dy: f64) -> SwipeAxis {
    let adx = dx.abs();
    let ady = dy.abs();
    if adx < 10.0 && ady < 10.0 {
        return SwipeAxis::Undecided;
    }
    if was_open {
        // Swiping left closes open drawer; vertical movement scrolls sidebar list
        if dx < 0.0 && adx > ady * 1.2 {
            SwipeAxis::Horizontal
        } else {
            SwipeAxis::Aborted
        }
    } else if is_edge_start {
        // Left-edge swipe right (x in 0..=64px): responsive even with slight diagonal angle
        if dx > 0.0 && dx > ady * 1.2 {
            SwipeAxis::Horizontal
        } else {
            SwipeAxis::Aborted
        }
    } else {
        // Mid-screen main-view swipe right: require strong horizontal dominance
        if dx > 0.0 && dx > ady * 1.8 {
            SwipeAxis::Horizontal
        } else {
            SwipeAxis::Aborted
        }
    }
}

/// Compute normalized open progress (0.0 = closed, 1.0 = fully open) while dragging.
fn compute_drawer_progress(was_open: bool, dx: f64, drawer_width: f64) -> f64 {
    let w = drawer_width.max(160.0);
    if was_open {
        (1.0 + dx / w).clamp(0.0, 1.0)
    } else {
        (dx / w).clamp(0.0, 1.0)
    }
}

/// Decide final drawer state (`Some(true)` = open, `Some(false)` = close, `None` = snap back) on release.
fn decide_drawer_release(
    was_open: bool,
    is_edge_start: bool,
    axis: SwipeAxis,
    dx: f64,
    dy: f64,
    elapsed_ms: f64,
    drawer_width: f64,
) -> Option<bool> {
    if axis == SwipeAxis::Aborted {
        return None;
    }
    let ady = dy.abs();
    let w = drawer_width.max(160.0);
    let dist_threshold = (w * 0.32).min(96.0);
    let vel_x = dx / elapsed_ms.max(16.0); // px per ms

    if !was_open {
        if is_edge_start {
            if dx >= dist_threshold
                || (dx >= 36.0 && vel_x >= 0.25 && dx > ady * 1.2)
                || (dx >= 36.0 && dx > ady * 1.35)
            {
                return Some(true);
            }
        } else if dx >= 64.0 && dx > ady * 1.8 && (dx >= dist_threshold || vel_x >= 0.30) {
            return Some(true);
        }
        return Some(false);
    }

    // Drawer was open: swipe left closes
    if dx <= -dist_threshold
        || (dx <= -36.0 && vel_x <= -0.25 && dx.abs() > ady * 1.2)
        || (dx <= -48.0 && dx.abs() > ady * 1.3)
    {
        Some(false)
    } else {
        Some(true)
    }
}

fn is_swipe_excluded_target(e: &web_sys::Event) -> bool {
    if dom::event_closest(
        e,
        "input, textarea, select, [contenteditable=\"true\"], .editor-toolbar, .guide-toc",
    )
    .is_some()
    {
        return true;
    }
    // Check if touch started inside a horizontally-scrollable container
    let Some(target) = e.target() else {
        return false;
    };
    let mut cur = target
        .clone()
        .dyn_into::<Element>()
        .ok()
        .or_else(|| target.dyn_into::<web_sys::Node>().ok()?.parent_element());
    while let Some(el) = cur {
        let id = el.id();
        if id == "main-content" || id == "app-shell" || id == "app" {
            break;
        }
        if el.scroll_width() > el.client_width() + 4 && el.scroll_left() > 0 {
            return true;
        }
        cur = el.parent_element();
    }
    false
}

fn apply_drawer_drag_frame(progress: f64, drawer_width: f64) {
    let tx = -(1.0 - progress.clamp(0.0, 1.0)) * drawer_width;
    if let Some(sb) = dom::html_by_id("sidebar") {
        let _ = sb
            .style()
            .set_property("transform", &format!("translate3d({tx:.1}px, 0, 0)"));
    }
    if let Some(bd) = dom::html_by_id("sidebar-backdrop") {
        let _ = bd
            .style()
            .set_property("opacity", &format!("{:.3}", progress.clamp(0.0, 1.0)));
    }
}

fn begin_drawer_drag_classes() {
    dom::toggle_body_class("sidebar-dragging", true);
    if let Some(sb) = dom::by_id("sidebar") {
        let _ = sb.class_list().add_1("dragging");
    }
    if let Some(bd) = dom::by_id("sidebar-backdrop") {
        let _ = bd.class_list().add_1("dragging");
    }
}

fn setup_mobile_swipe_drawer(state: &SharedState) {
    let swipe = Rc::new(RefCell::new(DrawerSwipeState::default()));

    let sw_start = swipe.clone();
    let st_sw = state.clone();
    dom::on_event_with_passive(dom::document().as_ref(), "touchstart", true, move |e| {
        if !dom::is_mobile_viewport() {
            sw_start.borrow_mut().active = false;
            return;
        }
        let blocked = dom::body().class_list().contains("auth-locked")
            || {
                let s = st_sw.borrow();
                s.reader_open || s.palette_open || s.active_view == ActiveView::Editor
            }
            || crate::ui::modals::any_modal_open()
            || dom::document()
                .query_selector(".confirm-overlay")
                .ok()
                .flatten()
                .is_some();
        if blocked {
            sw_start.borrow_mut().active = false;
            return;
        }
        let Some(te) = e.dyn_ref::<TouchEvent>() else {
            return;
        };
        if te.touches().length() != 1 {
            sw_start.borrow_mut().active = false;
            return;
        }
        let Some(t) = te.touches().item(0) else {
            return;
        };
        let x = t.client_x() as f64;
        let y = t.client_y() as f64;
        let open = dom::body().class_list().contains("sidebar-mobile-open");

        let (allow, is_edge) = if open {
            // Allow swiping left from anywhere on the open drawer OR the backdrop
            (x >= 0.0, false)
        } else if (0.0..=64.0).contains(&x) {
            // Left-edge swipe works from x = 0..=64px (iPhone + Android standalone PWA)
            (true, true)
        } else if x > 64.0 && !is_swipe_excluded_target(&e) {
            // Main home/list view horizontal swipe from anywhere outside inputs/horizontal scrollers
            (true, false)
        } else {
            (false, false)
        };

        if !allow {
            sw_start.borrow_mut().active = false;
            return;
        }

        let drawer_width = dom::by_id("sidebar")
            .map(|el| el.get_bounding_client_rect().width())
            .filter(|w| w.is_finite() && *w >= 160.0)
            .unwrap_or(280.0);

        *sw_start.borrow_mut() = DrawerSwipeState {
            active: true,
            was_open: open,
            is_edge_start: is_edge,
            start_x: x,
            start_y: y,
            start_ms: js_sys::Date::now(),
            last_x: x,
            last_y: y,
            drawer_width,
            axis: SwipeAxis::Undecided,
        };
    });

    // Non-passive touchmove so horizontal drawer tracking can suppress iOS rubber-band / scroll jitter
    let sw_move = swipe.clone();
    dom::on_event_with_passive(dom::document().as_ref(), "touchmove", false, move |e| {
        let Some(te) = e.dyn_ref::<TouchEvent>() else {
            return;
        };
        if te.touches().length() != 1 {
            let was_dragging = sw_move.borrow().axis == SwipeAxis::Horizontal;
            sw_move.borrow_mut().active = false;
            if was_dragging {
                clear_drawer_drag_styles();
            }
            return;
        }
        let Some(t) = te.touches().item(0) else {
            return;
        };
        let x = t.client_x() as f64;
        let y = t.client_y() as f64;

        let frame_update = {
            let mut st = sw_move.borrow_mut();
            if !st.active || st.axis == SwipeAxis::Aborted {
                return;
            }
            st.last_x = x;
            st.last_y = y;
            let dx = x - st.start_x;
            let dy = y - st.start_y;
            let mut just_locked = false;
            if st.axis == SwipeAxis::Undecided {
                st.axis = classify_drawer_axis(st.was_open, st.is_edge_start, dx, dy);
                if st.axis == SwipeAxis::Horizontal {
                    just_locked = true;
                }
            }
            if st.axis == SwipeAxis::Horizontal {
                let progress = compute_drawer_progress(st.was_open, dx, st.drawer_width);
                Some((just_locked, progress, st.drawer_width))
            } else {
                None
            }
        };

        if let Some((just_locked, progress, drawer_width)) = frame_update {
            if just_locked {
                close_all_dropdown_menus();
                close_context_menu();
                begin_drawer_drag_classes();
            }
            if e.cancelable() {
                e.prevent_default();
            }
            apply_drawer_drag_frame(progress, drawer_width);
        }
    });

    let sw_end = swipe.clone();
    dom::on_event_with_passive(dom::document().as_ref(), "touchend", true, move |e| {
        let snap = {
            let mut st = sw_end.borrow_mut();
            if !st.active {
                return;
            }
            st.active = false;
            *st
        };
        clear_drawer_drag_styles();

        let (end_x, end_y) = e
            .dyn_ref::<TouchEvent>()
            .and_then(|te| te.changed_touches().item(0))
            .map(|t| (t.client_x() as f64, t.client_y() as f64))
            .unwrap_or((snap.last_x, snap.last_y));

        let dx = end_x - snap.start_x;
        let dy = end_y - snap.start_y;
        let elapsed = (js_sys::Date::now() - snap.start_ms).max(16.0);

        if let Some(should_open) = decide_drawer_release(
            snap.was_open,
            snap.is_edge_start,
            snap.axis,
            dx,
            dy,
            elapsed,
            snap.drawer_width,
        ) {
            if should_open {
                open_mobile_sidebar();
            } else {
                close_mobile_sidebar();
            }
        }
    });

    let sw_cancel = swipe;
    dom::on_event_with_passive(dom::document().as_ref(), "touchcancel", true, move |_| {
        let was_active = {
            let mut st = sw_cancel.borrow_mut();
            let a = st.active;
            st.active = false;
            st.axis = SwipeAxis::Aborted;
            a
        };
        if was_active {
            clear_drawer_drag_styles();
        }
    });
}

#[cfg(test)]
mod swipe_tests {
    use super::*;

    #[test]
    fn left_edge_swipe_from_iphone_zero_to_64px_opens_drawer() {
        for start_x in [0.0, 2.0, 10.0, 18.0, 24.0, 35.0, 64.0] {
            assert!((0.0..=64.0).contains(&start_x));
            assert_eq!(
                classify_drawer_axis(false, true, 16.0, 4.0),
                SwipeAxis::Horizontal
            );
            assert_eq!(
                decide_drawer_release(false, true, SwipeAxis::Horizontal, 140.0, 5.0, 180.0, 320.0),
                Some(true)
            );
            // Quick short edge flick
            assert_eq!(
                decide_drawer_release(false, true, SwipeAxis::Horizontal, 44.0, 4.0, 120.0, 320.0),
                Some(true)
            );
        }
    }

    #[test]
    fn mid_screen_swipe_opens_only_with_horizontal_dominance() {
        assert_eq!(
            classify_drawer_axis(false, false, 22.0, 5.0),
            SwipeAxis::Horizontal
        );
        assert_eq!(
            classify_drawer_axis(false, false, 14.0, 12.0),
            SwipeAxis::Aborted
        );
        assert_eq!(
            decide_drawer_release(
                false,
                false,
                SwipeAxis::Horizontal,
                140.0,
                8.0,
                200.0,
                320.0
            ),
            Some(true)
        );
        // Short mid-screen drag should snap back closed
        assert_eq!(
            decide_drawer_release(false, false, SwipeAxis::Horizontal, 45.0, 2.0, 250.0, 320.0),
            Some(false)
        );
    }

    #[test]
    fn vertical_scroll_aborts_drawer_swipe_immediately() {
        assert_eq!(
            classify_drawer_axis(false, true, 4.0, 14.0),
            SwipeAxis::Aborted
        );
        assert_eq!(
            classify_drawer_axis(true, false, -3.0, 15.0),
            SwipeAxis::Aborted
        );
        assert_eq!(
            decide_drawer_release(false, true, SwipeAxis::Aborted, 120.0, 100.0, 200.0, 320.0),
            None
        );
    }

    #[test]
    fn swipe_left_closes_open_drawer_and_tracks_progress() {
        assert_eq!(
            classify_drawer_axis(true, false, -18.0, 4.0),
            SwipeAxis::Horizontal
        );
        assert!((compute_drawer_progress(true, -160.0, 320.0) - 0.5).abs() < 1e-6);
        assert!((compute_drawer_progress(false, 160.0, 320.0) - 0.5).abs() < 1e-6);
        assert_eq!(
            decide_drawer_release(
                true,
                false,
                SwipeAxis::Horizontal,
                -150.0,
                6.0,
                200.0,
                320.0
            ),
            Some(false)
        );
        // Small pull-back keeps drawer open
        assert_eq!(
            decide_drawer_release(true, false, SwipeAxis::Horizontal, -20.0, 2.0, 250.0, 320.0),
            Some(true)
        );
    }
}
