use base64::{Engine as _, engine::general_purpose::STANDARD};
use tauri::{AppHandle, Url, WebviewWindow};
use yaznot_core::guide::build_guide_print_html;
use yaznot_core::i18n::Lang;

use crate::commands::{require_main, save_dialog};
use crate::paths;
use crate::results::{SaveResult, SimpleResult};

#[tauri::command]
pub async fn save_text_file(
    app: AppHandle,
    window: WebviewWindow,
    title: String,
    text: String,
    ext: String,
) -> SaveResult {
    if let Err(err) = require_main(&window) {
        return SaveResult::error(err);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let ext = match ext.as_str() {
            "md" => "md",
            "html" => "html",
            _ => "txt",
        };
        let filter_name = match ext {
            "md" => "Markdown",
            "html" => "HTML",
            _ => "Metin Dosyası",
        };
        let dialog_title = match ext {
            "md" => "Markdown Olarak Dışa Aktar",
            "html" => "HTML Olarak Dışa Aktar",
            _ => "TXT Olarak Dışa Aktar",
        };
        let file_name = format!("{}.{ext}", paths::safe_file_name(&title, "belge"));

        let Some(path) = save_dialog(&app, dialog_title, &file_name, filter_name, &[ext]) else {
            return SaveResult::canceled();
        };

        // UTF-8 BOM yalnızca düz .txt dosyalarında (eski Windows Not Defteri uyumluluğu);
        // .md ve .html ayrıştırıcılarını bozmamak için BOM eklenmez.
        let write_res = if ext == "txt" {
            std::fs::write(&path, format!("\u{FEFF}{text}"))
        } else {
            std::fs::write(&path, text.as_bytes())
        };
        match write_res {
            Ok(()) => SaveResult::ok(&path),
            Err(err) => SaveResult::error(err.to_string()),
        }
    })
    .await
    .unwrap_or_else(|err| SaveResult::error(err.to_string()))
}

/// Kılavuz PDF'i `yaznot_core::guide::build_guide_print_html` ile üretilip
/// doğrudan kullanıcının seçtiği PDF dosyasına yazdırılır (statik PDF gömülmez).
#[tauri::command]
pub async fn save_guide_pdf(
    app: AppHandle,
    window: WebviewWindow,
    lang: Option<String>,
) -> SaveResult {
    if let Err(err) = require_main(&window) {
        return SaveResult::error(err);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let parsed_lang = Lang::from_code(lang.as_deref().unwrap_or("tr"));
        let (title, file_name): (&str, &str) = match parsed_lang {
            Lang::En => ("Save the user guide", "YazNot-User-Guide.pdf"),
            Lang::Tr => ("Kullanım Kılavuzunu Kaydet", "YazNot-Kullanim-Kilavuzu.pdf"),
        };

        let Some(path) = save_dialog(&app, title, file_name, "PDF", &["pdf"]) else {
            return SaveResult::canceled();
        };

        let logo_data_url = app
            .asset_resolver()
            .get("logo-mark.png".to_string())
            .map(|asset| format!("data:image/png;base64,{}", STANDARD.encode(&asset.bytes)))
            .unwrap_or_default();

        let html = build_guide_print_html(parsed_lang, &logo_data_url);
        match crate::commands::pdf::render_to_file(&app, &html, &path) {
            Ok(()) => SaveResult::ok(&path),
            Err(err) => err.into_save_result(),
        }
    })
    .await
    .unwrap_or_else(|err| SaveResult::error(err.to_string()))
}

#[tauri::command]
pub async fn open_external(window: WebviewWindow, url: String) -> SimpleResult {
    if let Err(err) = require_main(&window) {
        return SimpleResult {
            ok: false,
            error: Some(err),
        };
    }
    let Ok(parsed) = Url::parse(&url) else {
        return SimpleResult {
            ok: false,
            error: Some("Geçersiz bağlantı".into()),
        };
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return SimpleResult {
            ok: false,
            error: Some("Yalnızca http/https bağlantıları açılabilir".into()),
        };
    }
    if parsed.host_str().is_none() {
        return SimpleResult {
            ok: false,
            error: Some("Geçersiz bağlantı".into()),
        };
    }
    let target = parsed.to_string();
    tauri::async_runtime::spawn_blocking(move || match open::that_detached(&target) {
        Ok(()) => SimpleResult {
            ok: true,
            error: None,
        },
        Err(err) => SimpleResult {
            ok: false,
            error: Some(err.to_string()),
        },
    })
    .await
    .unwrap_or_else(|err| SimpleResult {
        ok: false,
        error: Some(err.to_string()),
    })
}

#[tauri::command]
pub async fn open_backups_folder(app: AppHandle, window: WebviewWindow) -> SimpleResult {
    if let Err(err) = require_main(&window) {
        return SimpleResult {
            ok: false,
            error: Some(err),
        };
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dirs = match paths::ensure(&app) {
            Ok(dirs) => dirs,
            Err(err) => {
                return SimpleResult {
                    ok: false,
                    error: Some(err),
                };
            }
        };
        match open::that_detached(&dirs.backups) {
            Ok(()) => SimpleResult {
                ok: true,
                error: None,
            },
            Err(err) => SimpleResult {
                ok: false,
                error: Some(err.to_string()),
            },
        }
    })
    .await
    .unwrap_or_else(|err| SimpleResult {
        ok: false,
        error: Some(err.to_string()),
    })
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmOptions {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub confirm_label: String,
}

#[tauri::command]
pub async fn confirm(app: AppHandle, window: WebviewWindow, opts: ConfirmOptions) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

    if require_main(&window).is_err() {
        return false;
    }

    tauri::async_runtime::spawn_blocking(move || {
        let title = if opts.title.is_empty() {
            "Onay"
        } else {
            &opts.title
        };
        let confirm_label = if opts.confirm_label.is_empty() {
            "Onayla"
        } else {
            &opts.confirm_label
        };
        let mut message = opts.message;
        if !opts.detail.is_empty() {
            message.push_str("\n\n");
            message.push_str(&opts.detail);
        }

        app.dialog()
            .message(message)
            .title(title)
            .buttons(MessageDialogButtons::OkCancelCustom(
                confirm_label.to_string(),
                "İptal".to_string(),
            ))
            .blocking_show()
    })
    .await
    .unwrap_or(false)
}
