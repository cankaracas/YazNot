//! Compile-time bilingual Turkish / English localization (`Lang::{Tr, En}`).
//! Zero runtime DOM walking or `MutationObserver` overhead.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Tr,
    En,
}

impl Lang {
    pub fn from_code(s: &str) -> Self {
        if s.eq_ignore_ascii_case("en") || s.to_ascii_lowercase().starts_with("en-") {
            Self::En
        } else {
            Self::Tr
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
        }
    }

    pub const fn locale(self) -> &'static str {
        match self {
            Self::Tr => "tr-TR",
            Self::En => "en-US",
        }
    }

    #[inline]
    pub const fn pick(self, tr: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Tr => tr,
            Self::En => en,
        }
    }
}

pub fn fmt_notes(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} not"),
        Lang::En => format!("{n} {}", if n == 1 { "note" } else { "notes" }),
    }
}

pub fn fmt_sections(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} bölüm"),
        Lang::En => format!("{n} {}", if n == 1 { "section" } else { "sections" }),
    }
}

pub fn fmt_items(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} öğe"),
        Lang::En => format!("{n} {}", if n == 1 { "item" } else { "items" }),
    }
}

pub fn fmt_groups(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} grup"),
        Lang::En => format!("{n} {}", if n == 1 { "group" } else { "groups" }),
    }
}

pub fn fmt_words(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} kelime"),
        Lang::En => format!("{n} {}", if n == 1 { "word" } else { "words" }),
    }
}

pub fn fmt_read_min(lang: Lang, mins: usize) -> String {
    match lang {
        Lang::Tr => format!("{mins} dk"),
        Lang::En => format!("{mins} min"),
    }
}

pub fn fmt_selected(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} not seçildi"),
        Lang::En => format!("{n} selected"),
    }
}

pub fn fmt_pending(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => format!("{n} bekliyor…"),
        Lang::En => format!("{n} pending…"),
    }
}

pub fn fmt_offline(lang: Lang, n: usize) -> String {
    match lang {
        Lang::Tr => {
            if n > 0 {
                format!("Çevrimdışı ({n})")
            } else {
                "Çevrimdışı".to_string()
            }
        }
        Lang::En => {
            if n > 0 {
                format!("Offline ({n})")
            } else {
                "Offline".to_string()
            }
        }
    }
}

pub fn fmt_grouped_sub(lang: Lang, groups: usize, notes: usize) -> String {
    format!("{} · {}", fmt_groups(lang, groups), fmt_notes(lang, notes))
}

/// Translate raw Supabase GoTrue / network error strings into clear user-facing messages
/// plus optional rate-limit cooldown in seconds.
pub fn describe_auth_error(lang: Lang, raw: &str) -> (String, Option<u32>) {
    let text = raw.trim();
    let lower = text.to_ascii_lowercase();

    // Extract "after N second(s)"
    let cooldown = extract_cooldown_seconds(&lower);
    if lower.contains("over_email_send_rate_limit")
        || lower.contains("only request this after")
        || cooldown.is_some()
    {
        let secs = cooldown.unwrap_or(60);
        let msg = match lang {
            Lang::Tr => {
                format!("Çok sık kod istedin. Güvenlik için {secs} saniye sonra tekrar dene.")
            }
            Lang::En => {
                format!("You requested codes too often. For security, try again in {secs} seconds.")
            }
        };
        return (msg, Some(secs));
    }

    if lower.contains("email_address_not_authorized") {
        return (
            lang.pick(
                "Bu adrese e-posta gönderim izni yok. Yöneticinin Supabase panelinde özel SMTP yapılandırması gerekiyor.",
                "Sending email to this address is not allowed. The administrator needs to configure custom SMTP in Supabase.",
            )
            .to_string(),
            None,
        );
    }

    if lower.contains("email_address_invalid") || lower.contains("invalid email") {
        return (
            lang.pick(
                "E-posta adresi geçersiz görünüyor. Adresi kontrol et.",
                "That email looks invalid. Check the address.",
            )
            .to_string(),
            None,
        );
    }

    if lower.contains("email_provider_disabled") {
        return (
            lang.pick(
                "E-posta ile giriş şu anda kapalı. Google ile giriş yapmayı dene.",
                "Email sign-in is currently off. Try signing in with Google.",
            )
            .to_string(),
            None,
        );
    }

    if lower.contains("token has expired")
        || lower.contains("otp_expired")
        || lower.contains("invalid token")
        || lower.contains("invalid otp")
    {
        return (
            lang.pick(
                "Kod geçersiz veya süresi dolmuş. Yeni kod isteyip tekrar dene.",
                "The code is invalid or has expired. Request a new code and try again.",
            )
            .to_string(),
            None,
        );
    }

    if lower.contains("access_denied")
        || lower.contains("user cancelled")
        || lower.contains("user canceled")
    {
        return (
            lang.pick("Giriş işlemi iptal edildi.", "Sign-in was cancelled.")
                .to_string(),
            None,
        );
    }

    if lower.contains("pkce code_verifier missing") {
        return (
            lang.pick(
                "Giriş oturumu zaman aşımına uğradı. Lütfen tekrar giriş yap.",
                "Sign-in session timed out. Please try signing in again.",
            )
            .to_string(),
            None,
        );
    }

    if lower.contains("no-user")
        || lower.contains("session refresh failed")
        || lower.contains("missing refresh token")
    {
        return (
            lang.pick(
                "Oturumun süresi doldu. Lütfen tekrar giriş yap.",
                "Your session expired. Please sign in again.",
            )
            .to_string(),
            None,
        );
    }

    if lower.contains("failed to fetch")
        || lower.contains("load failed")
        || lower.contains("networkerror")
        || lower.contains("network request failed")
        || lower.contains("network")
        || lower.contains("timeout")
    {
        return (
            lang.pick(
                "Sunucuya ulaşılamadı. İnternet bağlantını kontrol edip tekrar dene.",
                "Could not reach the server. Check your connection and try again.",
            )
            .to_string(),
            None,
        );
    }

    if text.is_empty() {
        (
            lang.pick(
                "İşlem tamamlanamadı. Lütfen tekrar dene.",
                "Could not complete. Please try again.",
            )
            .to_string(),
            None,
        )
    } else {
        (text.to_string(), None)
    }
}

fn extract_cooldown_seconds(lower: &str) -> Option<u32> {
    let idx = lower.find("after ")?;
    let rest = lower[idx + 6..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let after_digits = rest[digits.len()..].trim_start();
    if after_digits.starts_with("second") {
        digits.parse::<u32>().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_error_extracts_cooldown_and_translates() {
        let (msg, secs) = describe_auth_error(
            Lang::En,
            "For security purposes, you can only request this after 42 seconds.",
        );
        assert_eq!(secs, Some(42));
        assert!(msg.contains("42"));
    }

    #[test]
    fn unit_formatters_handle_singular_and_plural() {
        assert_eq!(fmt_notes(Lang::En, 1), "1 note");
        assert_eq!(fmt_notes(Lang::En, 5), "5 notes");
        assert_eq!(fmt_notes(Lang::Tr, 5), "5 not");
        assert_eq!(fmt_sections(Lang::En, 1), "1 section");
        assert_eq!(fmt_sections(Lang::En, 3), "3 sections");
        assert_eq!(fmt_sections(Lang::Tr, 3), "3 bölüm");
    }

    #[test]
    fn auth_error_translates_ios_load_failed() {
        let (tr, _) = describe_auth_error(Lang::Tr, "TypeError: Load failed");
        let (en, _) = describe_auth_error(Lang::En, "TypeError: Load failed");
        assert!(tr.contains("Sunucuya"));
        assert!(en.contains("Could not reach"));
    }
}
