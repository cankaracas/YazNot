//! On-device Speech-to-Text (Duyu-small int8) UI, Cache Storage manager, SHA-256 verifier, MediaRecorder, and Web Worker bridge.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Array, Float32Array, Object, Reflect, Uint8Array};
use sha2::{Digest, Sha256};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortController, AnalyserNode, AudioBuffer, AudioContext, Blob, BlobEvent, BlobPropertyBag,
    Cache, Headers, HtmlButtonElement, HtmlInputElement, MediaRecorder, MediaRecorderOptions,
    MediaStream, MediaStreamConstraints, RequestInit, RequestMode, Response, ResponseInit, Worker,
};

use yaznot_cloud::config;
use yaznot_cloud::native_bridge;
use yaznot_cloud::vault::{self, WebLocalStorage};

fn to_mono_16k(channels: &[&[f32]], sample_rate: u32) -> Vec<f32> {
    if channels.is_empty() || channels[0].is_empty() || sample_rate == 0 {
        return Vec::new();
    }
    let len = channels.iter().map(|c| c.len()).min().unwrap_or(0);
    let mut mono = vec![0.0f32; len];
    let inv = 1.0 / channels.len() as f32;
    for ch in channels {
        for (dst, &src) in mono.iter_mut().zip(&ch[..len]) {
            *dst += src * inv;
        }
    }
    if sample_rate == 16_000 {
        return mono;
    }
    let out_len = ((len as f64) * 16_000.0 / f64::from(sample_rate))
        .round()
        .max(1.0) as usize;
    let ratio = f64::from(sample_rate) / 16_000.0;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx = (pos as usize).min(len - 1);
        let next = (idx + 1).min(len - 1);
        let frac = (pos - idx as f64) as f32;
        out.push(mono[idx] * (1.0 - frac) + mono[next] * frac);
    }
    out
}

use crate::dom;
use crate::state::SharedState;
use crate::ui::shell::show_toast;

const MODEL_REVISION: &str = "a9aa79751ea6e99c1e035fcb056318d5c1b67f13";
const MODEL_BASE: &str = "https://huggingface.co/KaanAydinli/Duyu-small/resolve/a9aa79751ea6e99c1e035fcb056318d5c1b67f13/";
const CACHE_NAME: &str = "yaznot-stt-duyu-small-int8-v1";
const MANIFEST_URL: &str = "https://yaznot.local/stt-manifest.json";
const WORKER_URL: &str = "stt/stt-worker.js";
const LANG_KEY: &str = "yaznot_stt_lang";
const MAX_RECORD_SECS: f64 = 120.0;
const MAX_AUDIO_SECS: f64 = 300.0;
const MIN_AUDIO_SECS: f64 = 0.35;

struct ModelFile {
    id: &'static str,
    path: &'static str,
    url_override: Option<&'static str>,
    size: usize,
    sha: &'static str,
}

const MODEL_FILES: &[ModelFile] = &[
    ModelFile {
        id: "pass",
        path: "int8/encoder_pass.onnx",
        url_override: None,
        size: 47593016,
        sha: "2a43a3bd75ee7da8796f9c41e5b41a00f7a9518907f65c210ca9a76f2eff22bd",
    },
    ModelFile {
        id: "engine",
        path: "engine.json",
        url_override: None,
        size: 540,
        sha: "66a661f4234fadac70d6e7910fd700be6307f2c2691563ff75553bb3c357b7dc",
    },
    ModelFile {
        id: "fbank",
        path: "fbank.npz",
        url_override: None,
        size: 84344,
        sha: "6d4f916ae5e170a56f73fc95f8f63b02e1d73c81b62cfd823609da9603bc7ad6",
    },
    ModelFile {
        id: "passes",
        path: "passes.npz",
        url_override: None,
        size: 3600,
        sha: "feacbb3296889a175d274d0e7e5f7fcb019811d51e083ce8f6209e03af0115a2",
    },
    ModelFile {
        id: "spm",
        path: "spm.model",
        url_override: None,
        size: 30775,
        sha: "3e2367ec7844d3ea222819bcb51a48068ae0169ef15e6b32d6cc57054b6e1205",
    },
    ModelFile {
        id: "pre",
        path: "int8/encoder_pre.onnx",
        url_override: None,
        size: 1288378,
        sha: "4953211efcf5ac624be5a78f7d5a8871355c0e0c5c78c7b4de554730c023274c",
    },
    ModelFile {
        id: "post",
        path: "int8/encoder_post.onnx",
        url_override: None,
        size: 533747,
        sha: "c0600b87e63596f60140c84c64836b9b40db9f3d10add2aab2067bb338b2bd03",
    },
    ModelFile {
        id: "decoder",
        path: "int8/decoder.onnx",
        url_override: None,
        size: 6417328,
        sha: "d580c32ccfaeaf45439f8eaff6908181b3568d818a3b6c12658545ce0364cab6",
    },
];

const DESKTOP_ORT_WASM: ModelFile = ModelFile {
    id: "ortWasm",
    path: "ort-wasm-simd-threaded.wasm",
    url_override: Some("https://yaznot.vercel.app/app/stt/ort-wasm-simd-threaded.wasm"),
    size: 11210254,
    sha: "71aef04959c5c1b6de461b6538e2058e306610034a85aad2742d0c7fd4533fe4",
};

#[derive(Default)]
struct SttRuntime {
    installed: bool,
    downloading: bool,
    worker: Option<Worker>,
    worker_ready: bool,
    worker_init_promise: Option<js_sys::Promise>,
    idle_timer: Option<i32>,
    _idle_cb: Option<Closure<dyn FnMut()>>,
    _worker_onmsg: Option<Closure<dyn FnMut(web_sys::MessageEvent)>>,
    _worker_onerr: Option<Closure<dyn FnMut(web_sys::ErrorEvent)>>,
    media_stream: Option<MediaStream>,
    recorder: Option<MediaRecorder>,
    chunks: Vec<Blob>,
    audio_ctx: Option<AudioContext>,
    analyser: Option<AnalyserNode>,
    tick_timer: Option<i32>,
    _ondata_cb: Option<Closure<dyn FnMut(BlobEvent)>>,
    _onstop_cb: Option<Closure<dyn FnMut()>>,
    _tick_cb: Option<Closure<dyn FnMut()>>,
    started_at: f64,
    stt_lang: String,
    abort_ctrl: Option<AbortController>,
    delete_armed_at: f64,
}

thread_local! {
    static STT: RefCell<SttRuntime> = RefCell::new(SttRuntime {
        stt_lang: "mix".to_string(),
        ..Default::default()
    });
}

fn required_files(is_desktop: bool) -> Vec<&'static ModelFile> {
    let mut list: Vec<&'static ModelFile> = MODEL_FILES.iter().collect();
    if is_desktop {
        list.push(&DESKTOP_ORT_WASM);
    }
    list
}

fn file_url(f: &ModelFile) -> String {
    match f.url_override {
        Some(u) => u.to_string(),
        None => format!("{MODEL_BASE}{}", f.path),
    }
}

pub fn open_stt_modal(state: &SharedState) {
    let is_desktop = state.borrow().is_desktop;
    let saved_lang = vault::KeyValueStorage::get(&WebLocalStorage, LANG_KEY)
        .filter(|v| v == "tr" || v == "en" || v == "mix")
        .unwrap_or_else(|| "mix".to_string());
    STT.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(id) = s.idle_timer.take() {
            dom::window().clear_timeout_with_handle(id);
        }
        s._idle_cb = None;
        s.stt_lang = saved_lang.clone();
    });
    set_stt_lang_ui(&saved_lang);

    let total_bytes: usize = required_files(is_desktop).iter().map(|f| f.size).sum();
    dom::set_text(
        "stt-download-size",
        &format!("~{:.1} MB", total_bytes as f64 / 1_000_000.0),
    );
    let lang = state.borrow().lang;
    dom::set_text("stt-delete-model", lang.pick("Modeli sil", "Delete model"));
    dom::set_text("stt-timer", "00:00");
    if let Some(res) = dom::textarea_by_id("stt-result") {
        res.set_value("");
    }
    set_btn_disabled("stt-insert", true);
    set_btn_disabled("stt-copy", true);
    dom::set_hidden("stt-error", true);
    dom::set_hidden("stt-progress", true);
    dom::set_hidden("stt-download-error", true);
    dom::set_hidden("stt-modal", false);
    dom::push_back_sentinel();

    let st_c = state.clone();
    spawn_local(async move {
        if inspect_model(is_desktop).await {
            STT.with(|s| s.borrow_mut().installed = true);
            dom::set_hidden("stt-download-view", true);
            dom::set_hidden("stt-main-view", false);
            let _ = ensure_worker(&st_c).await;
        } else {
            dom::set_hidden("stt-download-view", false);
            dom::set_hidden("stt-main-view", true);
        }
    });
}

pub fn close_stt_modal(state: &SharedState) {
    let downloading = STT.with(|s| s.borrow().downloading);
    if downloading {
        return;
    }
    stop_media(state);
    dom::set_hidden("stt-modal", true);
    let delay = if state.borrow().is_desktop {
        3_000
    } else {
        15_000
    };
    schedule_worker_release(state, delay);
}

fn sync_desktop_stt_busy(state: &SharedState) {
    let (is_desktop, busy) = {
        let s = state.borrow();
        (s.is_desktop, s.stt_busy || s.stt_recording)
    };
    if is_desktop {
        spawn_local(async move {
            let _ = native_bridge::set_stt_busy(busy).await;
        });
    }
}

fn create_audio_context() -> Option<AudioContext> {
    if let Ok(ctx) = AudioContext::new() {
        return Some(ctx);
    }
    let win = dom::window();
    let ctor = Reflect::get(
        win.as_ref(),
        &wasm_bindgen::JsValue::from_str("webkitAudioContext"),
    )
    .ok()
    .and_then(|v| v.dyn_into::<js_sys::Function>().ok())?;
    let val = Reflect::construct(&ctor, &Array::new()).ok()?;
    val.dyn_into::<AudioContext>().ok()
}

fn prepare_audio_context_in_gesture() {
    STT.with(|s| {
        let mut st = s.borrow_mut();
        if let Some(ref ctx) = st.audio_ctx {
            let _ = ctx.resume();
            return;
        }
        if let Some(ctx) = create_audio_context() {
            let _ = ctx.resume();
            st.audio_ctx = Some(ctx);
        }
    });
}

async fn open_cache(lang: yaznot_core::i18n::Lang) -> Result<Cache, String> {
    let caches = dom::window().caches().map_err(|_| {
        lang.pick(
            "Bu tarayıcıda çevrimdışı model önbelleği (Cache Storage) kullanılamıyor.",
            "Offline model storage (Cache Storage) is unavailable in this browser.",
        )
        .to_string()
    })?;
    let val = JsFuture::from(caches.open(CACHE_NAME))
        .await
        .map_err(|e| format!("{e:?}"))?;
    val.dyn_into::<Cache>().map_err(|_| {
        lang.pick("Model önbelleği açılamadı.", "Could not open model cache.")
            .to_string()
    })
}

async fn inspect_model(is_desktop: bool) -> bool {
    let Ok(cache) = open_cache(yaznot_core::i18n::Lang::Tr).await else {
        return false;
    };
    let Ok(mr) = JsFuture::from(cache.match_with_str(MANIFEST_URL)).await else {
        return false;
    };
    if mr.is_undefined() || mr.is_null() {
        return false;
    }
    for f in required_files(is_desktop) {
        let Ok(r) = JsFuture::from(cache.match_with_str(&file_url(f))).await else {
            return false;
        };
        if r.is_undefined() || r.is_null() {
            return false;
        }
    }
    true
}

async fn start_download(state: &SharedState) {
    let is_desktop = state.borrow().is_desktop;
    let lang = state.borrow().lang;
    let files = required_files(is_desktop);
    let total_bytes: usize = files.iter().map(|f| f.size).sum();

    let ctrl = AbortController::new().ok();
    let signal = ctrl.as_ref().map(|c| c.signal());
    STT.with(|s| {
        let mut s = s.borrow_mut();
        s.downloading = true;
        s.abort_ctrl = ctrl;
    });
    dom::set_hidden("stt-download-progress", false);
    dom::set_hidden("stt-download-error", true);
    set_btn_disabled("stt-download-btn", true);

    let result: Result<(), String> = async {
        let cache = open_cache(lang).await?;
        let mut done = 0usize;
        for f in &files {
            let url = file_url(f);
            let cached = JsFuture::from(cache.match_with_str(&url)).await.ok();
            let has_cached = cached.is_some_and(|v| !v.is_undefined() && !v.is_null());
            if !has_cached {
                let init = RequestInit::new();
                init.set_method("GET");
                init.set_mode(RequestMode::Cors);
                if let Some(ref sig) = signal {
                    init.set_signal(Some(sig));
                }
                let req = web_sys::Request::new_with_str_and_init(&url, &init)
                    .map_err(|e| format!("{e:?}"))?;
                let resp_v = JsFuture::from(dom::window().fetch_with_request(&req))
                    .await
                    .map_err(|_| lang.pick("Bağlantı hatası", "Connection error").to_string())?;
                let resp: Response = resp_v.dyn_into().map_err(|_| {
                    lang.pick("Beklenmeyen sunucu yanıtı", "Unexpected server response")
                        .to_string()
                })?;
                if !resp.ok() {
                    return Err(format!("HTTP {}", resp.status()));
                }
                let ab = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?)
                    .await
                    .map_err(|e| format!("{e:?}"))?;
                let u8arr = Uint8Array::new(&ab);
                if u8arr.length() as usize != f.size {
                    return Err(format!(
                        "{} {}",
                        f.path,
                        lang.pick("boyut uyuşmazlığı", "size mismatch")
                    ));
                }
                // SHA-256 verify via SubtleCrypto with pure-Rust sha2 fallback (works on non-HTTPS LAN too)
                let verified_hex: String = async {
                    if let Ok(crypto) = dom::window().crypto() {
                        let subtle = crypto.subtle();
                        if let Ok(dig_p) =
                            subtle.digest_with_str_and_buffer_source("SHA-256", &u8arr)
                            && let Ok(dig_ab) = JsFuture::from(dig_p).await
                        {
                            let dig = Uint8Array::new(&dig_ab).to_vec();
                            return dig.iter().map(|b| format!("{b:02x}")).collect();
                        }
                    }
                    let mut hasher = Sha256::new();
                    let bytes = u8arr.to_vec();
                    hasher.update(&bytes);
                    drop(bytes);
                    hasher
                        .finalize()
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect()
                }
                .await;
                if verified_hex != f.sha {
                    return Err(format!(
                        "{} {}",
                        f.path,
                        lang.pick("SHA-256 doğrulanamadı", "SHA-256 verification failed")
                    ));
                }
                let r_init = ResponseInit::new();
                let headers = Headers::new().map_err(|e| format!("{e:?}"))?;
                let _ = headers.set("content-type", "application/octet-stream");
                let _ = headers.set("content-length", &f.size.to_string());
                r_init.set_headers(&headers);
                let cached_resp =
                    Response::new_with_opt_buffer_source_and_init(Some(&u8arr), &r_init)
                        .map_err(|e| format!("{e:?}"))?;
                drop(u8arr);
                drop(ab);
                let _ = JsFuture::from(cache.put_with_str(&url, &cached_resp)).await;
                drop(cached_resp);
            }
            done += f.size;
            let pct = ((done as f64 / total_bytes as f64) * 100.0).round() as u32;
            update_progress(
                "stt-download-fill",
                "stt-download-status",
                "stt-download-percent",
                pct,
                f.path,
            );
        }
        let manifest_json =
            format!(r#"{{"version":1,"revision":"{MODEL_REVISION}","bytes":{total_bytes}}}"#);
        let m_init = ResponseInit::new();
        let m_resp = Response::new_with_opt_str_and_init(Some(&manifest_json), &m_init)
            .map_err(|e| format!("{e:?}"))?;
        let _ = JsFuture::from(cache.put_with_str(MANIFEST_URL, &m_resp)).await;
        Ok(())
    }
    .await;

    STT.with(|s| {
        let mut s = s.borrow_mut();
        s.downloading = false;
        s.abort_ctrl = None;
    });
    set_btn_disabled("stt-download-btn", false);

    match result {
        Ok(()) => {
            STT.with(|s| s.borrow_mut().installed = true);
            dom::set_hidden("stt-download-view", true);
            dom::set_hidden("stt-main-view", false);
            let _ = ensure_worker(state).await;
        }
        Err(e) => {
            dom::set_text("stt-download-error", &e);
            dom::set_hidden("stt-download-error", false);
            dom::set_hidden("stt-download-progress", true);
        }
    }
}

fn cleanup_worker() {
    STT.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(w) = s.worker.take() {
            w.set_onmessage(None);
            w.set_onerror(None);
            w.terminate();
        }
        s.worker_ready = false;
        s._worker_onmsg = None;
        s._worker_onerr = None;
    });
}

async fn ensure_worker(state: &SharedState) -> Result<(), String> {
    let (already, in_flight) = STT.with(|s| {
        let s = s.borrow();
        (
            s.worker_ready && s.worker.is_some(),
            s.worker_init_promise.clone(),
        )
    });
    if already {
        return Ok(());
    }
    if let Some(p) = in_flight {
        JsFuture::from(p).await.map_err(|e| format!("{e:?}"))?;
        return Ok(());
    }

    let resolve_outer: Rc<RefCell<Option<js_sys::Function>>> = Rc::new(RefCell::new(None));
    let reject_outer: Rc<RefCell<Option<js_sys::Function>>> = Rc::new(RefCell::new(None));
    let res_o = resolve_outer.clone();
    let rej_o = reject_outer.clone();
    let outer_promise = js_sys::Promise::new(&mut |resolve, reject| {
        *res_o.borrow_mut() = Some(resolve);
        *rej_o.borrow_mut() = Some(reject);
    });
    STT.with(|s| s.borrow_mut().worker_init_promise = Some(outer_promise));

    let res = ensure_worker_inner(state).await;
    STT.with(|s| s.borrow_mut().worker_init_promise = None);
    match &res {
        Ok(()) => {
            if let Some(f) = resolve_outer.borrow_mut().take() {
                let _ = f.call0(&wasm_bindgen::JsValue::NULL);
            }
        }
        Err(e) => {
            cleanup_worker();
            if let Some(f) = reject_outer.borrow_mut().take() {
                let _ = f.call1(
                    &wasm_bindgen::JsValue::NULL,
                    &wasm_bindgen::JsValue::from_str(e),
                );
            }
        }
    }
    res
}

async fn ensure_worker_inner(state: &SharedState) -> Result<(), String> {
    let is_desktop = state.borrow().is_desktop;
    let lang = state.borrow().lang;
    set_stage(
        lang.pick("Ses motoru hazırlanıyor…", "Preparing speech engine…"),
        5,
    );

    let cache = open_cache(lang).await?;
    let files_obj = Object::new();
    let transfer = Array::new();
    for f in required_files(is_desktop) {
        let rv = JsFuture::from(cache.match_with_str(&file_url(f)))
            .await
            .map_err(|e| format!("{e:?}"))?;
        let resp: Response = rv.dyn_into().map_err(|_| {
            format!(
                "{} {}",
                lang.pick("Eksik model dosyası:", "Missing model file:"),
                f.path
            )
        })?;
        let ab = JsFuture::from(resp.array_buffer().map_err(|e| format!("{e:?}"))?)
            .await
            .map_err(|e| format!("{e:?}"))?;
        let _ = Reflect::set(&files_obj, &wasm_bindgen::JsValue::from_str(f.id), &ab);
        transfer.push(&ab);
    }

    let worker_url = config::resolve_app_url(WORKER_URL);
    let worker = Worker::new(&worker_url).map_err(|e| {
        format!(
            "{} {e:?}",
            lang.pick(
                "Ses motoru başlatılamadı:",
                "Could not start speech engine:"
            )
        )
    })?;
    let res_fn: Rc<RefCell<Option<js_sys::Function>>> = Rc::new(RefCell::new(None));
    let rej_fn: Rc<RefCell<Option<js_sys::Function>>> = Rc::new(RefCell::new(None));
    let res_init = res_fn.clone();
    let rej_init = rej_fn.clone();
    let ready_promise = js_sys::Promise::new(&mut |resolve, reject| {
        *res_init.borrow_mut() = Some(resolve);
        *rej_init.borrow_mut() = Some(reject);
    });

    let st_m = state.clone();
    let res_c = res_fn.clone();
    let rej_c = rej_fn.clone();
    let onmsg =
        Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev: web_sys::MessageEvent| {
            let data = ev.data();
            let typ = Reflect::get(&data, &wasm_bindgen::JsValue::from_str("type"))
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default();
            match typ.as_str() {
                "ready" => {
                    STT.with(|s| s.borrow_mut().worker_ready = true);
                    if let Some(f) = res_c.borrow_mut().take() {
                        let _ = f.call0(&wasm_bindgen::JsValue::NULL);
                    }
                }
                "progress" => {
                    let pct = Reflect::get(&data, &wasm_bindgen::JsValue::from_str("value"))
                        .ok()
                        .and_then(|v| v.as_f64())
                        .map(|v| (v * 100.0).round() as u32)
                        .unwrap_or(0);
                    let lbl = Reflect::get(&data, &wasm_bindgen::JsValue::from_str("label"))
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_default();
                    set_stage(&lbl, pct);
                }
                "result" => {
                    let text = Reflect::get(&data, &wasm_bindgen::JsValue::from_str("text"))
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_default();
                    handle_transcription_result(&st_m, &text);
                }
                "error" => {
                    let cur_lang = st_m.borrow().lang;
                    let msg = Reflect::get(&data, &wasm_bindgen::JsValue::from_str("message"))
                        .ok()
                        .and_then(|v| v.as_string())
                        .unwrap_or_else(|| {
                            cur_lang
                                .pick("Ses çeviri hatası", "Speech recognition error")
                                .to_string()
                        });
                    if let Some(f) = rej_c.borrow_mut().take() {
                        let _ = f.call1(
                            &wasm_bindgen::JsValue::NULL,
                            &wasm_bindgen::JsValue::from_str(&msg),
                        );
                    } else {
                        handle_transcription_error(&st_m, &msg);
                    }
                }
                _ => {}
            }
        });
    worker.set_onmessage(Some(onmsg.as_ref().unchecked_ref()));

    let st_e = state.clone();
    let rej_e = rej_fn.clone();
    let onerr = Closure::<dyn FnMut(web_sys::ErrorEvent)>::new(move |ev: web_sys::ErrorEvent| {
        let cur_lang = st_e.borrow().lang;
        let msg = ev.message();
        let msg = if msg.is_empty() {
            cur_lang
                .pick(
                    "Ses motorunda beklenmeyen bir hata oluştu.",
                    "An unexpected speech engine error occurred.",
                )
                .to_string()
        } else {
            msg
        };
        // Defer cleanup_worker() to a microtask so `_worker_onerr` is never dropped while executing!
        spawn_local(async {
            cleanup_worker();
        });
        if let Some(f) = rej_e.borrow_mut().take() {
            let _ = f.call1(
                &wasm_bindgen::JsValue::NULL,
                &wasm_bindgen::JsValue::from_str(&msg),
            );
        } else {
            handle_transcription_error(&st_e, &msg);
        }
    });
    worker.set_onerror(Some(onerr.as_ref().unchecked_ref()));

    STT.with(|s| {
        let mut s = s.borrow_mut();
        s._worker_onmsg = Some(onmsg);
        s._worker_onerr = Some(onerr);
        s.worker = Some(worker.clone());
    });

    let init_msg = Object::new();
    let _ = Reflect::set(
        &init_msg,
        &wasm_bindgen::JsValue::from_str("type"),
        &wasm_bindgen::JsValue::from_str("init"),
    );
    let _ = Reflect::set(
        &init_msg,
        &wasm_bindgen::JsValue::from_str("files"),
        &files_obj,
    );
    let _ = Reflect::set(
        &init_msg,
        &wasm_bindgen::JsValue::from_str("threads"),
        &wasm_bindgen::JsValue::from_f64(1.0),
    );
    let _ = Reflect::set(
        &init_msg,
        &wasm_bindgen::JsValue::from_str("uiLang"),
        &wasm_bindgen::JsValue::from_str(lang.code()),
    );
    worker
        .post_message_with_transfer(&init_msg, &transfer)
        .map_err(|e| format!("{e:?}"))?;

    JsFuture::from(ready_promise)
        .await
        .map_err(|e| format!("{e:?}"))?;
    dom::set_hidden("stt-progress", true);
    Ok(())
}

fn handle_transcription_result(state: &SharedState, text: &str) {
    state.borrow_mut().stt_busy = false;
    sync_desktop_stt_busy(state);
    dom::set_hidden("stt-progress", true);
    set_btn_disabled("stt-record-btn", false);
    set_btn_disabled("stt-file-btn", false);
    let trimmed = text.trim();
    if let Some(ta) = dom::textarea_by_id("stt-result") {
        ta.set_value(trimmed);
    }
    set_btn_disabled("stt-insert", trimmed.is_empty());
    set_btn_disabled("stt-copy", trimmed.is_empty());
    if trimmed.is_empty() {
        let lang = state.borrow().lang;
        dom::set_text(
            "stt-error",
            lang.pick(
                "Ses anlaşılamadı. Daha yakından, net ve tek kişi konuşarak tekrar dene.",
                "Speech not recognized. Speak clearly and try again.",
            ),
        );
        dom::set_hidden("stt-error", false);
    }
}

fn handle_transcription_error(state: &SharedState, msg: &str) {
    state.borrow_mut().stt_busy = false;
    sync_desktop_stt_busy(state);
    dom::set_hidden("stt-progress", true);
    set_btn_disabled("stt-record-btn", false);
    set_btn_disabled("stt-file-btn", false);
    dom::set_text("stt-error", msg);
    dom::set_hidden("stt-error", false);
}

async fn start_recording(state: &SharedState) {
    let lang = state.borrow().lang;
    dom::set_hidden("stt-error", true);

    let has_media_recorder = Reflect::get(
        dom::window().as_ref(),
        &wasm_bindgen::JsValue::from_str("MediaRecorder"),
    )
    .ok()
    .is_some_and(|v| !v.is_undefined() && !v.is_null());
    if !has_media_recorder {
        dom::set_text(
            "stt-error",
            lang.pick(
                "Bu tarayıcı mikrofon kaydını desteklemiyor. Ses dosyası seçerek çevirebilirsin.",
                "This browser does not support microphone recording. You can pick an audio file instead.",
            ),
        );
        dom::set_hidden("stt-error", false);
        return;
    }

    let Some(nav) = dom::window().navigator().media_devices().ok() else {
        dom::set_text(
            "stt-error",
            lang.pick(
                "Mikrofona erişilemiyor. Güvenli (HTTPS) bağlantı gerekiyor.",
                "Cannot access microphone. A secure (HTTPS) connection is required.",
            ),
        );
        dom::set_hidden("stt-error", false);
        return;
    };
    let cons = MediaStreamConstraints::new();
    cons.set_audio(&wasm_bindgen::JsValue::TRUE);
    let Ok(p) = nav.get_user_media_with_constraints(&cons) else {
        dom::set_text(
            "stt-error",
            lang.pick("Mikrofona erişilemiyor.", "Cannot access microphone."),
        );
        dom::set_hidden("stt-error", false);
        return;
    };
    let stream_v = match JsFuture::from(p).await {
        Ok(v) => v,
        Err(err) => {
            let err_name = Reflect::get(&err, &wasm_bindgen::JsValue::from_str("name"))
                .ok()
                .and_then(|v| v.as_string())
                .unwrap_or_default();
            let msg = match err_name.as_str() {
                "NotAllowedError" | "PermissionDeniedError" => lang.pick(
                    "Mikrofon izni verilmedi. Tarayıcı veya cihaz ayarlarından mikrofona izin ver.",
                    "Microphone permission denied. Allow microphone access in your browser or device settings.",
                ),
                "NotFoundError" | "DevicesNotFoundError" => lang.pick(
                    "Kullanılabilir bir mikrofon bulunamadı.",
                    "No microphone was found on this device.",
                ),
                _ => lang.pick(
                    "Mikrofon başlatılamadı. Başka bir uygulama kullanıyor olabilir.",
                    "Could not start the microphone. Another app may be using it.",
                ),
            };
            dom::set_text("stt-error", msg);
            dom::set_hidden("stt-error", false);
            return;
        }
    };
    let Ok(stream) = stream_v.dyn_into::<MediaStream>() else {
        return;
    };

    let mut chosen_mime = String::new();
    let mut rec_opt: Option<MediaRecorder> = None;
    for mime in [
        "audio/webm;codecs=opus",
        "audio/webm",
        "audio/mp4;codecs=mp4a.40.2",
        "audio/mp4",
        "audio/aac",
    ] {
        if MediaRecorder::is_type_supported(mime) {
            let opts = MediaRecorderOptions::new();
            opts.set_mime_type(mime);
            if let Ok(rec) =
                MediaRecorder::new_with_media_stream_and_media_recorder_options(&stream, &opts)
            {
                chosen_mime = mime.to_string();
                rec_opt = Some(rec);
                break;
            }
        }
    }
    if rec_opt.is_none()
        && let Ok(rec) = MediaRecorder::new_with_media_stream(&stream)
    {
        chosen_mime = rec.mime_type();
        rec_opt = Some(rec);
    }
    let Some(rec) = rec_opt else {
        stop_media_stream_tracks(&stream);
        dom::set_text(
            "stt-error",
            lang.pick(
                "Ses kaydı bu cihazda başlatılamadı. Ses dosyası seçerek çevirebilirsin.",
                "Could not start audio recording on this device. You can pick an audio file instead.",
            ),
        );
        dom::set_hidden("stt-error", false);
        return;
    };

    STT.with(|s| {
        let mut s = s.borrow_mut();
        s.chunks.clear();
        s.media_stream = Some(stream.clone());
        s.recorder = Some(rec.clone());
        s.started_at = js_sys::Date::now();
    });
    state.borrow_mut().stt_recording = true;
    sync_desktop_stt_busy(state);

    let ondata = Closure::<dyn FnMut(BlobEvent)>::new(|ev: BlobEvent| {
        if let Some(b) = ev.data()
            && b.size() > 0.0
        {
            STT.with(|s| s.borrow_mut().chunks.push(b));
        }
    });
    rec.set_ondataavailable(Some(ondata.as_ref().unchecked_ref()));

    let st_stop = state.clone();
    let mime_for_blob = chosen_mime.clone();
    let onstop = Closure::<dyn FnMut()>::new(move || {
        let chunks = STT.with(|s| std::mem::take(&mut s.borrow_mut().chunks));
        // Defer stop_media to avoid dropping active recorder callbacks synchronously
        let st_clean = st_stop.clone();
        spawn_local(async move {
            stop_media(&st_clean);
        });
        let arr = Array::new();
        for c in chunks {
            arr.push(&c);
        }
        let blob_res = if !mime_for_blob.is_empty() {
            let bag = BlobPropertyBag::new();
            bag.set_type(&mime_for_blob);
            Blob::new_with_blob_sequence_and_options(&arr, &bag)
        } else {
            Blob::new_with_blob_sequence(&arr)
        };
        if let Ok(blob) = blob_res {
            let st_p = st_stop.clone();
            spawn_local(async move { process_audio_blob(&st_p, blob).await });
        }
    });
    rec.set_onstop(Some(onstop.as_ref().unchecked_ref()));

    // iOS Safari MP4/AAC recordings corrupt when split with timeslice; record continuously
    if chosen_mime.is_empty()
        || chosen_mime.starts_with("audio/mp4")
        || chosen_mime.starts_with("audio/aac")
        || dom::is_ios_safari()
    {
        let _ = rec.start();
    } else {
        let _ = rec.start_with_time_slice(250);
    }
    if let Some(btn) = dom::by_id("stt-record-btn") {
        let _ = btn.class_list().add_1("recording");
    }
    dom::set_text(
        "stt-record-label",
        lang.pick("Kaydı bitir", "Stop recording"),
    );
    set_btn_disabled("stt-file-btn", true);

    // Timer + level meter
    let st_t = state.clone();
    let tick = Closure::<dyn FnMut()>::new(move || {
        let elapsed = (js_sys::Date::now() - STT.with(|s| s.borrow().started_at)) / 1000.0;
        let m = (elapsed as u32) / 60;
        let sec = (elapsed as u32) % 60;
        dom::set_text("stt-timer", &format!("{m:02}:{sec:02}"));
        if let Some(an) = STT.with(|s| s.borrow().analyser.clone()) {
            let len = (an.frequency_bin_count() as usize).max(1);
            let mut buf = vec![0u8; len];
            an.get_byte_time_domain_data(&mut buf);
            let peak = buf
                .iter()
                .map(|&v| (v as f64 - 128.0).abs() / 128.0)
                .fold(0.0_f64, f64::max);
            let pct = (peak * 180.0).clamp(4.0, 100.0).round() as u32;
            if let Some(fill) = dom::html_by_id("stt-level-fill") {
                let _ = fill.style().set_property("width", &format!("{pct}%"));
            }
        }
        if elapsed >= MAX_RECORD_SECS {
            let st_end = st_t.clone();
            spawn_local(async move {
                stop_recording(&st_end);
            });
        }
    });
    let tick_id = dom::window()
        .set_interval_with_callback_and_timeout_and_arguments_0(tick.as_ref().unchecked_ref(), 200)
        .ok();
    STT.with(|s| {
        let mut s = s.borrow_mut();
        s._ondata_cb = Some(ondata);
        s._onstop_cb = Some(onstop);
        s._tick_cb = Some(tick);
        s.tick_timer = tick_id;
    });
    // Reuse AudioContext already unlocked inside the user tap gesture (critical for iOS Safari)
    let ctx_opt = STT
        .with(|s| s.borrow().audio_ctx.clone())
        .or_else(create_audio_context);
    if let Some(ctx) = ctx_opt {
        let _ = ctx.resume();
        if let Ok(src) = ctx.create_media_stream_source(&stream)
            && let Ok(an) = ctx.create_analyser()
        {
            an.set_fft_size(512);
            let _ = src.connect_with_audio_node(&an);
            STT.with(|s| {
                let mut st = s.borrow_mut();
                st.audio_ctx = Some(ctx);
                st.analyser = Some(an);
            });
        } else {
            let _ = ctx.close();
            STT.with(|s| s.borrow_mut().audio_ctx = None);
        }
    }
}

fn stop_recording(state: &SharedState) {
    let rec = STT.with(|s| s.borrow().recorder.clone());
    if let Some(r) = rec {
        let _ = r.stop();
    } else {
        stop_media(state);
    }
}

fn stop_media_stream_tracks(stream: &MediaStream) {
    let tracks = stream.get_tracks();
    for i in 0..tracks.length() {
        if let Ok(tr) = tracks.get(i).dyn_into::<web_sys::MediaStreamTrack>() {
            tr.stop();
        }
    }
}

fn stop_media(state: &SharedState) {
    state.borrow_mut().stt_recording = false;
    sync_desktop_stt_busy(state);
    let lang = state.borrow().lang;
    STT.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(id) = s.tick_timer.take() {
            dom::window().clear_interval_with_handle(id);
        }
        s._tick_cb = None;
        s._ondata_cb = None;
        if let Some(st) = s.media_stream.take() {
            stop_media_stream_tracks(&st);
        }
        if let Some(ctx) = s.audio_ctx.take() {
            let _ = ctx.close();
        }
        s.analyser = None;
        s.recorder = None;
    });
    if let Some(fill) = dom::html_by_id("stt-level-fill") {
        let _ = fill.style().set_property("width", "0%");
    }
    if let Some(btn) = dom::by_id("stt-record-btn") {
        let _ = btn.class_list().remove_1("recording");
    }
    dom::set_text(
        "stt-record-label",
        lang.pick("Kaydı başlat", "Start recording"),
    );
    set_btn_disabled("stt-file-btn", false);
}

async fn process_audio_blob(state: &SharedState, blob: Blob) {
    let lang = state.borrow().lang;
    if blob.size() < 10.0 {
        dom::set_text(
            "stt-error",
            lang.pick(
                "Kayıt boş görünüyor, tekrar dene.",
                "The recording seems empty. Try again.",
            ),
        );
        dom::set_hidden("stt-error", false);
        return;
    }
    state.borrow_mut().stt_busy = true;
    sync_desktop_stt_busy(state);
    set_btn_disabled("stt-record-btn", true);
    set_btn_disabled("stt-file-btn", true);
    set_stage(lang.pick("Ses çözümleniyor…", "Decoding audio…"), 5);

    let res: Result<(), String> = async {
        let ab = JsFuture::from(blob.array_buffer()).await.map_err(|_| {
            lang.pick("Ses verisi okunamadı.", "Could not read audio data.")
                .to_string()
        })?;
        let ctx = create_audio_context().ok_or_else(|| {
            lang.pick(
                "Bu tarayıcı ses çözümlemeyi desteklemiyor.",
                "This browser does not support audio decoding.",
            )
            .to_string()
        })?;
        let dec_p = ctx.decode_audio_data(&ab.unchecked_into()).map_err(|_| {
            lang.pick(
                "Ses biçimi çözümlenemedi. MP3, M4A veya WAV dene.",
                "Could not decode audio format. Try MP3, M4A, or WAV.",
            )
            .to_string()
        })?;
        let buf_v = JsFuture::from(dec_p).await.map_err(|_| {
            lang.pick(
                "Ses biçimi çözümlenemedi. Farklı bir kayıt veya dosya dene.",
                "Could not decode audio. Try a different recording or file.",
            )
            .to_string()
        })?;
        let _ = ctx.close();
        let abuf: AudioBuffer = buf_v.dyn_into().map_err(|_| {
            lang.pick("Ses çözümlenemedi.", "Audio decode failed.")
                .to_string()
        })?;
        let dur = abuf.duration();
        if dur < MIN_AUDIO_SECS {
            return Err(lang
                .pick(
                    "Kayıt çok kısa; en az birkaç kelime söyle.",
                    "Recording too short.",
                )
                .to_string());
        }
        if dur > MAX_AUDIO_SECS + 2.0 {
            return Err(lang
                .pick(
                    "Ses dosyası çok uzun (en fazla 5 dakika).",
                    "Audio too long (max 5 min).",
                )
                .to_string());
        }
        let nch = abuf.number_of_channels();
        let mut ch_vecs = Vec::with_capacity(nch as usize);
        for c in 0..nch {
            ch_vecs.push(abuf.get_channel_data(c).unwrap_or_default());
        }
        let slices: Vec<&[f32]> = ch_vecs.iter().map(|v| v.as_slice()).collect();
        let mono16k = to_mono_16k(&slices, abuf.sample_rate() as u32);
        drop(slices);
        drop(ch_vecs);
        drop(abuf);
        ensure_worker(state).await?;

        let worker = STT.with(|s| s.borrow().worker.clone()).ok_or_else(|| {
            lang.pick(
                "Ses motoru hazır değil. Pencereyi kapatıp tekrar aç.",
                "Speech engine is not ready. Close and reopen this window.",
            )
            .to_string()
        })?;
        let stt_lang = STT.with(|s| s.borrow().stt_lang.clone());
        let f32arr = Float32Array::from(mono16k.as_slice());
        let msg = Object::new();
        let _ = Reflect::set(
            &msg,
            &wasm_bindgen::JsValue::from_str("type"),
            &wasm_bindgen::JsValue::from_str("transcribe"),
        );
        let _ = Reflect::set(
            &msg,
            &wasm_bindgen::JsValue::from_str("id"),
            &wasm_bindgen::JsValue::from_f64(1.0),
        );
        let _ = Reflect::set(&msg, &wasm_bindgen::JsValue::from_str("audio"), &f32arr);
        let _ = Reflect::set(
            &msg,
            &wasm_bindgen::JsValue::from_str("lang"),
            &wasm_bindgen::JsValue::from_str(&stt_lang),
        );
        let _ = Reflect::set(
            &msg,
            &wasm_bindgen::JsValue::from_str("uiLang"),
            &wasm_bindgen::JsValue::from_str(lang.code()),
        );
        let _ = Reflect::set(
            &msg,
            &wasm_bindgen::JsValue::from_str("beam"),
            &wasm_bindgen::JsValue::from_f64(4.0),
        );
        let tr = Array::new();
        tr.push(&f32arr.buffer());
        worker
            .post_message_with_transfer(&msg, &tr)
            .map_err(|e| format!("{e:?}"))?;
        Ok(())
    }
    .await;

    if let Err(e) = res {
        handle_transcription_error(state, &e);
    }
}

fn schedule_worker_release(state: &SharedState, ms: i32) {
    let st_c = state.clone();
    STT.with(|s| {
        if let Some(id) = s.borrow_mut().idle_timer.take() {
            dom::window().clear_timeout_with_handle(id);
        }
        s.borrow_mut()._idle_cb = None;
        let cb = Closure::<dyn FnMut()>::new(move || {
            if st_c.borrow().stt_busy || st_c.borrow().stt_recording {
                return;
            }
            cleanup_worker();
            crate::shortcuts::trigger_v8_gc();
            if st_c.borrow().is_desktop {
                spawn_local(async {
                    let _ = native_bridge::set_stt_busy(false).await;
                    let _ = native_bridge::trim_helper_processes().await;
                });
            }
        });
        let id = dom::window()
            .set_timeout_with_callback_and_timeout_and_arguments_0(cb.as_ref().unchecked_ref(), ms)
            .ok();
        let mut s = s.borrow_mut();
        s.idle_timer = id;
        s._idle_cb = Some(cb);
    });
}

fn set_stage(label: &str, pct: u32) {
    dom::set_hidden("stt-progress", false);
    update_progress(
        "stt-progress-fill",
        "stt-progress-label",
        "stt-progress-percent",
        pct,
        label,
    );
}

fn update_progress(fill_id: &str, lbl_id: &str, pct_id: &str, pct: u32, label: &str) {
    let p = pct.min(100);
    if let Some(f) = dom::html_by_id(fill_id) {
        let _ = f.style().set_property("width", &format!("{p}%"));
    }
    dom::set_text(lbl_id, label);
    dom::set_text(pct_id, &format!("{p}%"));
}

fn set_btn_disabled(id: &str, dis: bool) {
    if let Some(b) = dom::by_id(id).and_then(|e| e.dyn_into::<HtmlButtonElement>().ok()) {
        b.set_disabled(dis);
    }
}

fn set_stt_lang_ui(lang: &str) {
    for (id, code) in [
        ("stt-lang-mix", "mix"),
        ("stt-lang-tr", "tr"),
        ("stt-lang-en", "en"),
    ] {
        if let Some(el) = dom::by_id(id) {
            let _ = if lang == code {
                el.class_list().add_1("active")
            } else {
                el.class_list().remove_1("active")
            };
        }
    }
}

pub fn setup_stt_events(state: &SharedState) {
    let st_cl = state.clone();
    dom::on_click_id("stt-close", move |_| close_stt_modal(&st_cl));

    if let Some(ov) = dom::by_id("stt-modal") {
        let ov_ref = ov.clone();
        let st_bd = state.clone();
        dom::on_event(ov.as_ref(), "click", move |e| {
            if e.target().as_ref() == Some(ov_ref.as_ref()) {
                close_stt_modal(&st_bd);
            }
        });
    }

    if let Some(res_ta) = dom::by_id("stt-result") {
        let res_ref = res_ta.clone();
        dom::on_event(res_ta.as_ref(), "input", move |_| {
            let empty = res_ref
                .clone()
                .dyn_into::<web_sys::HtmlTextAreaElement>()
                .map(|t| t.value().trim().is_empty())
                .unwrap_or(true);
            set_btn_disabled("stt-insert", empty);
            set_btn_disabled("stt-copy", empty);
        });
    }

    let st_dl = state.clone();
    dom::on_click_id("stt-download-btn", move |_| {
        let s = st_dl.clone();
        spawn_local(async move { start_download(&s).await });
    });

    let st_dc = state.clone();
    dom::on_click_id("stt-download-cancel", move |_| {
        let aborted = STT.with(|s| {
            let s = s.borrow();
            if s.downloading {
                if let Some(ref c) = s.abort_ctrl {
                    c.abort();
                }
                true
            } else {
                false
            }
        });
        if !aborted {
            close_stt_modal(&st_dc);
        }
    });

    let st_rec = state.clone();
    dom::on_click_id("stt-record-btn", move |_| {
        if st_rec.borrow().stt_recording {
            stop_recording(&st_rec);
        } else {
            // Unlock AudioContext synchronously inside the user gesture for iOS Safari
            prepare_audio_context_in_gesture();
            let s = st_rec.clone();
            spawn_local(async move { start_recording(&s).await });
        }
    });

    dom::on_click_id("stt-file-btn", |_| {
        if let Some(inp) = dom::html_by_id("stt-file-input") {
            inp.click();
        }
    });

    let st_fi = state.clone();
    if let Some(inp) = dom::by_id("stt-file-input") {
        let inp_ref = inp.clone();
        dom::on_event(inp.as_ref(), "change", move |_| {
            if let Ok(hi) = inp_ref.clone().dyn_into::<HtmlInputElement>()
                && let Some(files) = hi.files()
                && let Some(file) = files.get(0)
            {
                hi.set_value("");
                let s = st_fi.clone();
                spawn_local(async move { process_audio_blob(&s, file.into()).await });
            }
        });
    }

    for (id, code) in [
        ("stt-lang-mix", "mix"),
        ("stt-lang-tr", "tr"),
        ("stt-lang-en", "en"),
    ] {
        dom::on_click_id(id, move |_| {
            STT.with(|s| s.borrow_mut().stt_lang = code.to_string());
            vault::KeyValueStorage::set(&WebLocalStorage, LANG_KEY, code);
            set_stt_lang_ui(code);
        });
    }

    dom::on_click_id("stt-clear", |_| {
        if let Some(ta) = dom::textarea_by_id("stt-result") {
            ta.set_value("");
        }
        set_btn_disabled("stt-insert", true);
        set_btn_disabled("stt-copy", true);
    });

    let st_cp = state.clone();
    dom::on_click_id("stt-copy", move |_| {
        if let Some(ta) = dom::textarea_by_id("stt-result") {
            let txt = ta.value();
            if !txt.trim().is_empty() {
                let l = st_cp.borrow().lang;
                let nav = dom::window().navigator();
                let clip_opt =
                    Reflect::get(nav.as_ref(), &wasm_bindgen::JsValue::from_str("clipboard"))
                        .ok()
                        .filter(|v| !v.is_undefined() && !v.is_null())
                        .and_then(|v| v.dyn_into::<web_sys::Clipboard>().ok());
                let ta_fallback = ta.clone();
                spawn_local(async move {
                    let copied = if let Some(clip) = clip_opt {
                        JsFuture::from(clip.write_text(&txt)).await.is_ok()
                    } else {
                        false
                    };
                    let ok = if copied {
                        true
                    } else {
                        // iOS WebKit / non-HTTPS fallback via textarea select + execCommand("copy")
                        let _ = ta_fallback.focus();
                        ta_fallback.select();
                        let _ =
                            ta_fallback.set_selection_range(0, txt.encode_utf16().count() as u32);
                        #[allow(deprecated)]
                        let exec_ok = dom::document()
                            .dyn_into::<web_sys::HtmlDocument>()
                            .ok()
                            .and_then(|d| d.exec_command("copy").ok())
                            .unwrap_or(false);
                        exec_ok
                    };
                    if ok {
                        show_toast(
                            l.pick("Metin kopyalandı", "Text copied"),
                            Some("success"),
                            None,
                        );
                    } else {
                        show_toast(
                            l.pick(
                                "Panoya kopyalanamadı. Metni elle seçip kopyala.",
                                "Could not copy to clipboard. Select and copy the text manually.",
                            ),
                            Some("warning"),
                            None,
                        );
                    }
                });
            }
        }
    });

    let st_ins = state.clone();
    dom::on_click_id("stt-insert", move |_| {
        let txt = dom::textarea_by_id("stt-result")
            .map(|t| t.value())
            .unwrap_or_default();
        close_stt_modal(&st_ins);
        if !txt.trim().is_empty() {
            crate::ui::editor::insert_speech_text(&st_ins, &txt);
        }
    });

    let st_dm = state.clone();
    dom::on_click_id("stt-delete-model", move |_| {
        let (lang, busy) = {
            let st = st_dm.borrow();
            (st.lang, st.stt_busy || st.stt_recording)
        };
        if busy {
            show_toast(
                lang.pick(
                    "Önce aktif kaydı veya çeviriyi bitir.",
                    "Finish recording or transcription first.",
                ),
                Some("warning"),
                None,
            );
            return;
        }
        let now = js_sys::Date::now();
        let armed = STT.with(|s| {
            let mut s = s.borrow_mut();
            if now - s.delete_armed_at < 5000.0 {
                s.delete_armed_at = 0.0;
                true
            } else {
                s.delete_armed_at = now;
                false
            }
        });
        if !armed {
            dom::set_text(
                "stt-delete-model",
                lang.pick("Emin misin? Sil", "Are you sure? Delete"),
            );
            return;
        }
        dom::set_text("stt-delete-model", lang.pick("Modeli sil", "Delete model"));
        STT.with(|s| {
            let mut s = s.borrow_mut();
            if let Some(id) = s.idle_timer.take() {
                dom::window().clear_timeout_with_handle(id);
            }
            s._idle_cb = None;
            s.installed = false;
        });
        cleanup_worker();
        spawn_local(async move {
            if let Ok(caches) = dom::window().caches() {
                let _ = JsFuture::from(caches.delete(CACHE_NAME)).await;
            }
            dom::set_hidden("stt-main-view", true);
            dom::set_hidden("stt-download-view", false);
            show_toast(
                lang.pick(
                    "Ses modeli cihazdan silindi.",
                    "Speech model deleted from device.",
                ),
                Some("info"),
                None,
            );
        });
    });
}
