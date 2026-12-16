use base64::{Engine as _, engine::general_purpose::STANDARD};
use tauri::{AppHandle, WebviewWindow};

use crate::commands::{open_dialog, require_main};
use crate::results::PickImageResult;

const MAX_IMAGE_BYTES: u64 = 30 * 1024 * 1024;

const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "bmp", "ico", "avif", "tif", "tiff",
];

fn image_mime_for_ext(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("png"),
        "jpg" | "jpeg" | "jpe" | "jfif" => Some("jpeg"),
        "gif" => Some("gif"),
        "webp" => Some("webp"),
        "bmp" => Some("bmp"),
        "ico" => Some("x-icon"),
        "avif" => Some("avif"),
        "tif" | "tiff" => Some("tiff"),
        _ => None,
    }
}

#[tauri::command]
pub async fn pick_image(app: AppHandle, window: WebviewWindow) -> PickImageResult {
    if let Err(err) = require_main(&window) {
        return PickImageResult {
            ok: false,
            error: Some(err),
            ..Default::default()
        };
    }
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = open_dialog(&app, "Resim Seç", &[("Resimler", IMAGE_EXTENSIONS)]) else {
            return PickImageResult {
                ok: false,
                canceled: Some(true),
                ..Default::default()
            };
        };

        let ext = path
            .extension()
            .map(|value| value.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let Some(mime_ext) = image_mime_for_ext(&ext) else {
            return PickImageResult {
                ok: false,
                error: Some("Desteklenmeyen dosya türü".into()),
                ..Default::default()
            };
        };

        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) => {
                return PickImageResult {
                    ok: false,
                    error: Some(err.to_string()),
                    ..Default::default()
                };
            }
        };
        if meta.len() > MAX_IMAGE_BYTES {
            return PickImageResult {
                ok: false,
                error: Some("Dosya çok büyük (maks 30 MB)".into()),
                ..Default::default()
            };
        }

        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                return PickImageResult {
                    ok: false,
                    error: Some(err.to_string()),
                    ..Default::default()
                };
            }
        };

        PickImageResult {
            ok: true,
            data_url: Some(format!(
                "data:image/{mime_ext};base64,{}",
                STANDARD.encode(bytes)
            )),
            ..Default::default()
        }
    })
    .await
    .unwrap_or_else(|err| PickImageResult {
        ok: false,
        error: Some(err.to_string()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::image_mime_for_ext;

    #[test]
    fn image_mime_allowlist_rejects_svg_and_arbitrary_extensions() {
        assert_eq!(image_mime_for_ext("png"), Some("png"));
        assert_eq!(image_mime_for_ext("jfif"), Some("jpeg"));
        assert_eq!(image_mime_for_ext("webp"), Some("webp"));
        assert_eq!(image_mime_for_ext("svg"), None);
        assert_eq!(image_mime_for_ext("html"), None);
        assert_eq!(image_mime_for_ext("exe"), None);
        assert_eq!(image_mime_for_ext(""), None);
    }
}
