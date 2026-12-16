use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Manager};

/// YazNot veri klasörü (%APPDATA%\YazNot on Windows).
/// Mevcut kullanıcı notları, yedekler ve pencere durumu ile uyumludur.
pub fn root(app: &AppHandle) -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        if let Ok(home) = app.path().home_dir() {
            let config = home.join(".config").join("YazNot");
            if config.is_dir() {
                return config;
            }
        }
    }
    app.path()
        .data_dir()
        .map(|dir| dir.join("YazNot"))
        .unwrap_or_else(|_| PathBuf::from("YazNot"))
}

pub struct Dirs {
    pub data: PathBuf,
    pub backups: PathBuf,
}

pub fn ensure(app: &AppHandle) -> Result<Dirs, String> {
    let root = root(app);
    let data = root.join("data");
    let backups = root.join("backups");
    for dir in [&root, &data, &backups] {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    Ok(Dirs { data, backups })
}

/// Dosyayı aynı dizinde geçici bir dosyaya yazıp atomik olarak hedefe taşır.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("yaznot");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.tmp-{}-{seq}", std::process::id()));

    std::fs::write(&tmp_path, bytes)?;
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

/// Anahtar adları yalnızca güvenli karakterlerden oluşabilir (yol aşımı koruması).
pub fn safe_key(key: &str) -> Option<&str> {
    if key.is_empty() || key.len() > 64 {
        return None;
    }
    let valid = key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if valid { Some(key) } else { None }
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim();
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Dosya adı olarak kullanılabilecek hâle getirir; kontrol karakterlerini,
/// yol aşımı noktalarını ve Windows ayrılmış aygıt adlarını engeller.
pub fn safe_file_name(name: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut in_bad = false;
    for ch in name.trim().chars() {
        if ch.is_control() || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !in_bad {
                out.push('-');
                in_bad = true;
            }
        } else {
            in_bad = false;
            out.push(ch);
        }
    }
    let trimmed = out.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.is_empty() {
        return fallback.to_string();
    }
    if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_key_blocks_traversal() {
        assert_eq!(safe_key("sections_1-a"), Some("sections_1-a"));
        assert_eq!(safe_key("../secret"), None);
        assert_eq!(safe_key(""), None);
        assert_eq!(safe_key(&"a".repeat(65)), None);
    }

    #[test]
    fn safe_file_name_blocks_reserved_control_and_dots() {
        assert_eq!(safe_file_name("Not: 1/2*3?", "belge"), "Not- 1-2-3-");
        assert_eq!(safe_file_name("..", "belge"), "belge");
        assert_eq!(safe_file_name("   ...  ", "belge"), "belge");
        assert_eq!(safe_file_name("CON", "belge"), "_CON");
        assert_eq!(safe_file_name("nul.txt", "belge"), "_nul.txt");
        assert_eq!(safe_file_name("a\x00b.", "belge"), "a-b");
    }

    #[test]
    fn write_atomic_creates_and_replaces_file() {
        let dir = std::env::temp_dir().join(format!("yaznot-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("state.json");
        write_atomic(&file, b"first").expect("write first");
        assert_eq!(std::fs::read(&file).unwrap(), b"first");
        write_atomic(&file, b"second").expect("overwrite atomically");
        assert_eq!(std::fs::read(&file).unwrap(), b"second");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
