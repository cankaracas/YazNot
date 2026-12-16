use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::commands::{open_dialog, require_main, save_dialog};
use crate::paths;
use crate::results::{AutoBackupResult, ImportResult, SaveResult};
use crate::utc;

const KEEP_COPIES: usize = 7;
const AUTO_PREFIX: &str = "yaznot-oto-";
const USER_PREFIX: &str = "yaznot-yedek-";
const MAX_BACKUP_BYTES: u64 = 80 * 1024 * 1024;

#[tauri::command]
pub async fn export_backup(app: AppHandle, window: WebviewWindow, payload: Value) -> SaveResult {
    if let Err(err) = require_main(&window) {
        return SaveResult::error(err);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let file_name = format!("{USER_PREFIX}{}.json", utc::file_stamp(&utc::now()));
        let Some(path) = save_dialog(&app, "Yedek Oluştur", &file_name, "YazNot Yedek", &["json"])
        else {
            return SaveResult::canceled();
        };
        let body = match serde_json::to_string_pretty(&payload) {
            Ok(body) => body,
            Err(err) => return SaveResult::error(err.to_string()),
        };
        match paths::write_atomic(&path, body.as_bytes()) {
            Ok(()) => SaveResult::ok(&path),
            Err(err) => SaveResult::error(err.to_string()),
        }
    })
    .await
    .unwrap_or_else(|err| SaveResult::error(err.to_string()))
}

/// Yedek dosyasını açar. `path` verilirse diyalog gösterilmez (bulunan yedek).
#[tauri::command]
pub async fn import_backup(
    app: AppHandle,
    window: WebviewWindow,
    path: Option<String>,
) -> ImportResult {
    if let Err(err) = require_main(&window) {
        return ImportResult {
            ok: false,
            error: Some(err),
            ..Default::default()
        };
    }
    tauri::async_runtime::spawn_blocking(move || {
        let selected = match path {
            Some(path) => {
                let path = PathBuf::from(path);
                if !is_allowed_backup_path(&app, &path) {
                    return ImportResult {
                        ok: false,
                        error: Some("Bu dosya bir YazNot yedeği değil.".into()),
                        ..Default::default()
                    };
                }
                path
            }
            None => match open_dialog(&app, "Yedekten Geri Yükle", &[("YazNot Yedek", &["json"])])
            {
                Some(path) => path,
                None => {
                    return ImportResult {
                        ok: false,
                        canceled: Some(true),
                        ..Default::default()
                    };
                }
            },
        };

        if !is_plausible_backup_file(&selected) {
            return ImportResult {
                ok: false,
                error: Some("Yedek dosyası okunamadı.".into()),
                ..Default::default()
            };
        }

        let raw = match std::fs::read_to_string(&selected) {
            Ok(raw) => raw,
            Err(err) => {
                return ImportResult {
                    ok: false,
                    error: Some(err.to_string()),
                    ..Default::default()
                };
            }
        };
        let raw = raw.trim_start_matches('\u{FEFF}');
        match serde_json::from_str::<Value>(raw) {
            Ok(data) => ImportResult {
                ok: true,
                data: Some(data),
                file_name: selected
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string()),
                ..Default::default()
            },
            Err(err) => ImportResult {
                ok: false,
                error: Some(format!("Geçersiz yedek dosyası: {err}")),
                ..Default::default()
            },
        }
    })
    .await
    .unwrap_or_else(|err| ImportResult {
        ok: false,
        error: Some(err.to_string()),
        ..Default::default()
    })
}

/// Günlük otomatik yedek; hesap başına son 7 kopya tutulur.
#[tauri::command]
pub async fn auto_backup(
    app: AppHandle,
    window: WebviewWindow,
    payload: Value,
) -> AutoBackupResult {
    if let Err(err) = require_main(&window) {
        return AutoBackupResult {
            ok: false,
            error: Some(err),
            ..Default::default()
        };
    }
    tauri::async_runtime::spawn_blocking(move || {
        let dirs = match paths::ensure(&app) {
            Ok(dirs) => dirs,
            Err(err) => {
                return AutoBackupResult {
                    ok: false,
                    error: Some(err),
                    ..Default::default()
                };
            }
        };

        let raw_uid = payload
            .get("account_uid")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let uid = sanitize_uid(raw_uid);
        let day = utc::day(&utc::now());
        let file_name = match &uid {
            Some(uid) => format!("{AUTO_PREFIX}{uid}-{day}.json"),
            None => format!("{AUTO_PREFIX}{day}.json"),
        };
        let file_path = dirs.backups.join(&file_name);

        let body = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".into());
        if let Err(err) = paths::write_atomic(&file_path, body.as_bytes()) {
            return AutoBackupResult {
                ok: false,
                error: Some(err.to_string()),
                ..Default::default()
            };
        }

        let mut files: Vec<String> = std::fs::read_dir(&dirs.backups)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
            .filter(|name| is_auto_backup(name, uid.as_deref()))
            .collect();
        files.sort();

        while files.len() > KEEP_COPIES {
            let oldest = files.remove(0);
            let _ = std::fs::remove_file(dirs.backups.join(oldest));
        }

        AutoBackupResult {
            ok: true,
            file_path: Some(file_path.display().to_string()),
            count: Some(files.len()),
            ..Default::default()
        }
    })
    .await
    .unwrap_or_else(|err| AutoBackupResult {
        ok: false,
        error: Some(err.to_string()),
        ..Default::default()
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupFile {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: u64,
    pub kind: &'static str,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FoundBackups {
    pub ok: bool,
    pub backups: Vec<BackupFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Kullanıcının bilgisayarında duran YazNot yedeklerini bulur.
#[tauri::command]
pub async fn find_backups(app: AppHandle, window: WebviewWindow) -> FoundBackups {
    if let Err(err) = require_main(&window) {
        return FoundBackups {
            ok: false,
            error: Some(err),
            ..Default::default()
        };
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut candidates = Vec::new();

        if let Ok(downloads) = app.path().download_dir() {
            collect_candidates(&downloads, "backup", &mut candidates);
        }
        if let Ok(desktop) = app.path().desktop_dir() {
            collect_candidates(&desktop, "backup", &mut candidates);
        }
        collect_candidates(&paths::root(&app).join("backups"), "auto", &mut candidates);

        candidates.sort_by_key(|a| std::cmp::Reverse(a.modified));

        let mut seen = HashSet::new();
        let mut backups = Vec::with_capacity(5);
        for cand in candidates {
            let dedup_key = std::fs::canonicalize(&cand.path)
                .unwrap_or_else(|_| cand.path.clone())
                .to_string_lossy()
                .to_ascii_lowercase();
            if !seen.insert(dedup_key) {
                continue;
            }
            if !has_sections_array_marker(&cand.path) {
                continue;
            }
            backups.push(BackupFile {
                name: cand.name,
                path: cand.path.display().to_string(),
                size: cand.size,
                modified: cand.modified,
                kind: cand.kind,
            });
            if backups.len() >= 5 {
                break;
            }
        }
        FoundBackups {
            ok: true,
            backups,
            error: None,
        }
    })
    .await
    .unwrap_or_else(|err| FoundBackups {
        ok: false,
        backups: Vec::new(),
        error: Some(err.to_string()),
    })
}

fn is_plausible_backup_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.len() > 0 && meta.len() <= MAX_BACKUP_BYTES
}

/// Yalnızca uygulamanın izin verdiği klasörlerdeki, YazNot adlandırma kuralına
/// uyan yedekleri okur. Arayüzden gelen serbest bir yol ile rastgele dosya
/// okunmasını engeller.
fn is_allowed_backup_path(app: &AppHandle, path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".json") {
        return false;
    }
    if !(name.starts_with(USER_PREFIX) || name.starts_with(AUTO_PREFIX)) {
        return false;
    }
    if !is_plausible_backup_file(path) {
        return false;
    }
    let Ok(canonical) = std::fs::canonicalize(path) else {
        return false;
    };
    let canonical = canonical.to_string_lossy().to_ascii_lowercase();
    let mut roots = vec![paths::root(app).join("backups")];
    if let Ok(downloads) = app.path().download_dir() {
        roots.push(downloads);
    }
    if let Ok(desktop) = app.path().desktop_dir() {
        roots.push(desktop);
    }
    roots.into_iter().any(|root| {
        std::fs::canonicalize(root)
            .map(|root| path_is_within(Path::new(&canonical), &root))
            .unwrap_or(false)
    })
}

fn path_is_within(path: &Path, root: &Path) -> bool {
    let path: Vec<String> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let root: Vec<String> = root
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    path.starts_with(&root)
}

struct BackupCandidate {
    name: String,
    path: PathBuf,
    size: u64,
    modified: u64,
    kind: &'static str,
}

fn collect_candidates(dir: &Path, kind: &'static str, out: &mut Vec<BackupCandidate>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let wanted = if kind == "backup" {
        USER_PREFIX
    } else {
        AUTO_PREFIX
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.ends_with(".json") || !name.starts_with(wanted) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_BACKUP_BYTES {
            continue;
        }
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(BackupCandidate {
            name,
            path: entry.path(),
            size: meta.len(),
            modified,
            kind,
        });
    }
}

/// 80 MB'a varan yedekleri tam JSON ağacına ayrıştırmadan yalnızca başlangıç JSON nesnesi
/// ve `"sections": [` alanının varlığını akan 64 KB tamponla doğrular.
fn has_sections_array_marker(path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    const CHUNK: usize = 64 * 1024;
    const OVERLAP: usize = 32;
    let mut buf = vec![0u8; CHUNK + OVERLAP];
    let mut carry = 0usize;
    let mut checked_start = false;

    loop {
        let n = match file.read(&mut buf[carry..carry + CHUNK]) {
            Ok(0) => return false,
            Ok(n) => n,
            Err(_) => return false,
        };
        let total = carry + n;
        let slice = &buf[..total];
        if !checked_start {
            checked_start = true;
            let trimmed = slice.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(slice);
            let first = trimmed.iter().find(|b| !b.is_ascii_whitespace());
            if first != Some(&b'{') {
                return false;
            }
        }
        if contains_sections_array_key(slice) {
            return true;
        }
        carry = total.min(OVERLAP);
        buf.copy_within(total - carry..total, 0);
    }
}

fn contains_sections_array_key(bytes: &[u8]) -> bool {
    const KEY: &[u8] = b"\"sections\"";
    let mut i = 0usize;
    while i + KEY.len() < bytes.len() {
        if &bytes[i..i + KEY.len()] == KEY {
            let mut j = i + KEY.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b':' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'[' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn sanitize_uid(value: &str) -> Option<String> {
    let valid = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if valid { Some(value.to_string()) } else { None }
}

fn is_auto_backup(name: &str, uid: Option<&str>) -> bool {
    let Some(rest) = name.strip_prefix(AUTO_PREFIX) else {
        return false;
    };
    let Some(stamp) = rest.strip_suffix(".json") else {
        return false;
    };
    let stamp = match uid {
        Some(uid) => {
            let Some(stamp) = stamp.strip_prefix(uid) else {
                return false;
            };
            let Some(stamp) = stamp.strip_prefix('-') else {
                return false;
            };
            stamp
        }
        None => stamp,
    };
    is_day(stamp)
}

fn is_day(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| index == 4 || index == 7 || byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_shape_is_strict() {
        assert!(is_day("2026-11-07"));
        assert!(!is_day("2026-1-07"));
        assert!(!is_day("2026-11-7"));
        assert!(!is_day("2026_11_07"));
        assert!(!is_day("2026-11-07x"));
    }

    #[test]
    fn uid_backups_do_not_match_anonymous_pattern() {
        assert!(is_auto_backup("yaznot-oto-2026-11-07.json", None));
        assert!(!is_auto_backup("yaznot-oto-abc-2026-11-07.json", None));
        assert!(is_auto_backup(
            "yaznot-oto-abc-2026-11-07.json",
            Some("abc")
        ));
        assert!(!is_auto_backup(
            "yaznot-oto-abcd-2026-11-07.json",
            Some("abc")
        ));
        assert!(!is_auto_backup("yaznot-yedek-2026-11-07.json", None));
    }

    #[test]
    fn uid_rejects_unsafe_characters() {
        assert_eq!(sanitize_uid("abc-123"), Some("abc-123".into()));
        assert_eq!(sanitize_uid("abc_123"), None);
        assert_eq!(sanitize_uid("abc/123"), None);
        assert_eq!(sanitize_uid(""), None);
    }

    #[test]
    fn sections_marker_detects_compact_pretty_and_rejects_invalid() {
        assert!(contains_sections_array_key(
            br#"{"yaznot_version":"1.0.0","sections":[]}"#
        ));
        assert!(contains_sections_array_key(
            b"{\n  \"sections\" : [\n  ]\n}"
        ));
        assert!(!contains_sections_array_key(br#"{"sections":{}}"#));
        assert!(!contains_sections_array_key(br#"{"other":[]}"#));
    }
}
