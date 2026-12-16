use std::path::Path;

use tauri::{AppHandle, WebviewWindow};

use crate::paths;
use crate::results::SaveResult;

pub enum PdfError {
    Unsupported(String),
    Failed(String),
}

impl PdfError {
    pub fn into_save_result(self) -> SaveResult {
        match self {
            Self::Unsupported(message) => SaveResult {
                ok: false,
                unsupported: Some(true),
                error: Some(message),
                ..Default::default()
            },
            Self::Failed(message) => SaveResult::error(message),
        }
    }
}

/// PDF dışa aktarma.
#[tauri::command]
pub async fn export_pdf(
    app: AppHandle,
    window: WebviewWindow,
    title: String,
    html: String,
) -> SaveResult {
    if let Err(message) = crate::commands::require_main(&window) {
        return SaveResult::error(message);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let file_name = format!("{}.pdf", paths::safe_file_name(&title, "belge"));

        #[cfg(windows)]
        {
            match render::print_html(&app, &html, &file_name) {
                Ok(result) => result,
                Err(err) => err.into_save_result(),
            }
        }

        #[cfg(not(windows))]
        {
            let _ = (app, html, file_name);
            SaveResult::unsupported()
        }
    })
    .await
    .unwrap_or_else(|err| SaveResult::error(err.to_string()))
}

/// Verilen tam HTML belgesini doğrudan hedef PDF dosyasına yazdırır.
pub fn render_to_file(app: &AppHandle, html: &str, path: &Path) -> Result<(), PdfError> {
    #[cfg(windows)]
    {
        render::render_to_file(app, html, path)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, html, path);
        Err(PdfError::Unsupported(
            "Bu platformda henüz desteklenmiyor.".into(),
        ))
    }
}

#[allow(dead_code)]
pub fn document(html: &str) -> String {
    let body = yaznot_core::html::sanitize_html(html);
    format!(
        "<!DOCTYPE html><html lang=\"tr\"><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data: blob: https:; style-src 'unsafe-inline'; script-src 'none'; object-src 'none'; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'\">\
         <style>\
         html,body{{margin:0;padding:0;background:#fff;color:#111;}}\
         body{{font-family:\"Segoe UI\",Roboto,Arial,Helvetica,sans-serif;font-size:13pt;line-height:1.6;padding:48px;}}\
         h1,h2,h3{{font-weight:700;margin:0.6em 0 0.3em;page-break-after:avoid;}}\
         p,div{{margin:0.4em 0;}}\
         img{{max-width:100%;height:auto;}}\
         b,strong{{font-weight:700;}}i,em{{font-style:italic;}}u{{text-decoration:underline;}}\
         mark{{background:#ffe08a;color:#1a1a1a;}}\
         blockquote{{margin:0.6em 0;padding-left:14px;border-left:3px solid #ddd;color:#444;}}\
         </style></head><body>{body}</body></html>"
    )
}

#[cfg(windows)]
mod render {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex, OnceLock, mpsc};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use tauri::webview::PageLoadEvent;
    use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_7, ICoreWebView2PrintSettings,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{HSTRING, Interface};

    use super::{PdfError, document};
    use crate::commands::save_dialog;
    use crate::results::SaveResult;

    fn print_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    pub fn print_html(
        app: &AppHandle,
        html: &str,
        file_name: &str,
    ) -> Result<SaveResult, PdfError> {
        let Some(path) = save_dialog(app, "PDF Olarak Dışa Aktar", file_name, "PDF", &["pdf"])
        else {
            return Ok(SaveResult::canceled());
        };
        let page = document(html);
        render_to_file(app, &page, &path)?;
        Ok(SaveResult::ok(&path))
    }

    pub fn render_to_file(app: &AppHandle, page: &str, path: &Path) -> Result<(), PdfError> {
        static EXPORT_SEQ: AtomicU64 = AtomicU64::new(1);

        // Eşzamanlı PDF dışa aktarımlarında WebView2 profil çakışmasını önle.
        let _guard = print_lock().lock().unwrap_or_else(|e| e.into_inner());

        let script = format!(
            "document.open();document.write({});document.close();",
            serde_json::to_string(page).map_err(|e| PdfError::Failed(e.to_string()))?
        );

        let seq = EXPORT_SEQ.fetch_add(1, Ordering::Relaxed);
        let label = format!(
            "print-{}-{seq}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let loaded = Arc::new(AtomicBool::new(false));
        let loaded_flag = loaded.clone();

        // Ayrı WebView2 veri klasörü: ikinci pencerenin açılamaması
        // (HRESULT 0x8007139F) sorununu önler.
        let print_data_dir = app
            .path()
            .app_local_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir())
            .join(format!("print-webview-{seq}"));
        let _ = std::fs::create_dir_all(&print_data_dir);

        let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("print.html".into()))
            .data_directory(print_data_dir.clone())
            .additional_browser_args(crate::window_state::LOW_RAM_BROWSER_ARGS)
            .title("YazNot")
            .visible(false)
            .inner_size(900.0, 1200.0)
            .on_page_load(move |webview, payload| {
                if payload.event() == PageLoadEvent::Finished
                    && !loaded_flag.swap(true, Ordering::SeqCst)
                {
                    let _ = webview.eval(&script);
                }
            })
            .build()
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&print_data_dir);
                PdfError::Failed(e.to_string())
            })?;

        // `print.html` yüklendikten sonra düzenin oturmasını bekle (görsel varsa biraz daha uzun).
        let mut waited = 0u64;
        while !loaded.load(Ordering::SeqCst) && waited < 5_000 {
            std::thread::sleep(Duration::from_millis(25));
            waited += 25;
        }
        let has_images = page.contains("<img") || page.contains("<IMG");
        let settle_ms = if has_images { 650 } else { 200 };
        std::thread::sleep(Duration::from_millis(settle_ms));

        let destination = path.to_path_buf();
        let (tx, rx) = mpsc::channel::<Result<(), PdfError>>();

        let dispatch = window.with_webview(move |webview| {
            let controller = webview.controller();
            let core = match unsafe { controller.CoreWebView2() } {
                Ok(core) => core,
                Err(err) => {
                    let _ = tx.send(Err(PdfError::Unsupported(format!(
                        "WebView2 çekirdeği alınamadı: {err}"
                    ))));
                    return;
                }
            };
            let core: ICoreWebView2_7 = match core.cast() {
                Ok(core) => core,
                Err(err) => {
                    let _ = tx.send(Err(PdfError::Unsupported(format!(
                        "PDF motoru bulunamadı: {err}"
                    ))));
                    return;
                }
            };
            let sender = tx.clone();
            let handler = PrintToPdfCompletedHandler::create(Box::new(move |status, succeeded| {
                if status.is_ok() && succeeded {
                    let _ = sender.send(Ok(()));
                } else {
                    let _ = sender.send(Err(PdfError::Failed(format!(
                        "PDF yazdırılamadı: {status:?}"
                    ))));
                }
                Ok(())
            }));
            let target = HSTRING::from(destination.to_string_lossy().as_ref());
            if let Err(err) =
                unsafe { core.PrintToPdf(&target, None::<&ICoreWebView2PrintSettings>, &handler) }
            {
                let _ = tx.send(Err(PdfError::Failed(err.to_string())));
            }
        });

        let cleanup_dir = print_data_dir.clone();
        let cleanup = move || {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1000));
                let _ = std::fs::remove_dir_all(&cleanup_dir);
            });
        };

        if let Err(err) = dispatch {
            let _ = window.close();
            cleanup();
            crate::memory::schedule_post_child_trim(app);
            return Err(PdfError::Failed(err.to_string()));
        }

        let outcome = rx.recv_timeout(Duration::from_secs(30));
        let _ = window.close();
        cleanup();
        crate::memory::schedule_post_child_trim(app);
        match outcome {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(err),
            Err(_) => Err(PdfError::Failed(
                "PDF oluşturma zaman aşımına uğradı".into(),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::document;

    #[test]
    fn document_sanitizes_scripts_and_event_handlers() {
        let doc = document(
            r#"<p onclick="evil()">Merhaba</p><script>alert(1)</script><a href="javascript:x">link</a>"#,
        );
        assert!(doc.contains("<p>Merhaba</p>"));
        assert!(!doc.contains("<script"));
        assert!(!doc.contains("onclick"));
        assert!(!doc.contains("javascript:"));
        assert!(doc.contains("Content-Security-Policy"));
        let style_pos = doc.find("<style>").expect("style tag");
        let head_end = doc.find("</head>").expect("head close");
        assert!(style_pos < head_end, "<style> must sit inside <head>");
    }

    #[test]
    fn document_preserves_safe_formatting() {
        let doc = document("<h1>Başlık</h1><p><b>Kalın</b> ve <mark>vurgulu</mark></p>");
        assert!(doc.contains("<h1>Başlık</h1>"));
        assert!(doc.contains("<b>Kalın</b>"));
        assert!(doc.contains("<mark>vurgulu</mark>"));
    }
}
