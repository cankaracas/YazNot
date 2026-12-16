//! Core text utilities: HTML escaping, Turkish lowercasing/slugify, filename sanitization, and quickHash.

/// Escape HTML entities matching `ui/app.js:escapeHtml` (includes single quote `&#39;`).
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Escape HTML entities matching `ui/cloud-api.js:escapeHtmlSimple` and `build-guide.mjs:escapeHtml`.
pub fn escape_html_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Turkish locale-aware lowercasing (`İ` -> `i`, `I` -> `ı`, matching `toLocaleLowerCase('tr')`).
pub fn tr_lower(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            'İ' => out.push('i'),
            'I' => {
                // `I` followed by combining dot above (U+0307) maps to dotted `i` in Turkish locale.
                if chars.peek() == Some(&'\u{0307}') {
                    chars.next();
                    out.push('i');
                } else {
                    out.push('ı');
                }
            }
            'Ç' => out.push('ç'),
            'Ğ' => out.push('ğ'),
            'Ö' => out.push('ö'),
            'Ş' => out.push('ş'),
            'Ü' => out.push('ü'),
            other => {
                for lc in other.to_lowercase() {
                    out.push(lc);
                }
            }
        }
    }
    out
}

/// Turkish-aware URL/ID slug generator matching `scripts/build-guide.mjs:slugify`.
pub fn slugify(text: &str) -> String {
    let mut mapped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'ç' | 'Ç' => mapped.push('c'),
            'ğ' | 'Ğ' => mapped.push('g'),
            'ı' | 'İ' => mapped.push('i'),
            'ö' | 'Ö' => mapped.push('o'),
            'ş' | 'Ş' => mapped.push('s'),
            'ü' | 'Ü' => mapped.push('u'),
            other => {
                for lc in other.to_lowercase() {
                    mapped.push(lc);
                }
            }
        }
    }
    let mut slug = String::with_capacity(mapped.len());
    let mut in_dash = false;
    for ch in mapped.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            slug.push(ch);
            in_dash = false;
        } else if !in_dash {
            slug.push('-');
            in_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    let truncated: String = trimmed.chars().take(60).collect();
    if truncated.is_empty() {
        "section".to_string()
    } else {
        truncated
    }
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

/// Sanitize export filenames matching `ui/cloud-api.js:sanitizeFileName`
/// while rejecting control chars, dot-traversal, trailing dots, and Windows device names.
pub fn sanitize_file_name(name: &str) -> String {
    sanitize_file_name_with_fallback(name, "belge")
}

/// Sanitize export filenames with a caller-supplied localized fallback when the result is empty.
pub fn sanitize_file_name_with_fallback(name: &str, fallback: &str) -> String {
    let default_fb = if fallback.trim().is_empty() {
        "document"
    } else {
        fallback.trim()
    };
    let trimmed = if name.is_empty() { default_fb } else { name }.trim();
    let mut replaced = String::with_capacity(trimmed.len());
    let mut in_bad = false;
    for ch in trimmed.chars() {
        if ch.is_control() || matches!(ch, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            if !in_bad {
                replaced.push('-');
                in_bad = true;
            }
        } else {
            in_bad = false;
            replaced.push(ch);
        }
    }
    let collapsed = collapse_whitespace(&replaced);
    let cleaned = collapsed.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if cleaned.is_empty() {
        return default_fb.to_string();
    }
    if is_windows_reserved_name(cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned.to_string()
    }
}

pub(crate) fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            in_ws = false;
            out.push(ch);
        }
    }
    out
}

fn to_radix_36(mut n: u32) -> String {
    if n == 0 {
        return "0".to_string();
    }
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut buf = Vec::with_capacity(8);
    while n > 0 {
        buf.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    buf.reverse();
    // INFALLIBLE: `DIGITS` contains only ASCII bytes.
    String::from_utf8(buf).expect("ascii radix36")
}

/// Fast UTF-16 DJB2-XOR hash matching `ui/cloud-api.js:quickHash`.
pub fn quick_hash(s: &str) -> String {
    let mut h: i32 = 5381;
    let mut utf16_len = 0usize;
    for unit in s.encode_utf16() {
        h = (h.wrapping_shl(5).wrapping_add(h)) ^ i32::from(unit);
        utf16_len += 1;
    }
    format!("{}:{utf16_len}", to_radix_36(h as u32))
}

/// Strip whitespace and zero-width characters from emails matching `auth.js:normalizeEmail`.
pub fn normalize_email(raw: &str) -> String {
    raw.chars()
        .filter(|c| {
            !c.is_whitespace() && !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}')
        })
        .collect::<String>()
        .to_lowercase()
}
