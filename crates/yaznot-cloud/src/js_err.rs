//! Error types, JS/WASM interop error extraction, and cross-target time helpers.

use std::fmt;

use wasm_bindgen::JsValue;

#[derive(Debug, Clone)]
pub struct CloudError {
    pub message: String,
    pub status: Option<u16>,
}

impl CloudError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status: None,
        }
    }

    pub fn http(status: u16, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            status: Some(status),
        }
    }
}

impl fmt::Display for CloudError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.status {
            Some(code) => write!(f, "HTTP {code}: {}", self.message),
            None => write!(f, "{}", self.message),
        }
    }
}

impl std::error::Error for CloudError {}

impl From<serde_json::Error> for CloudError {
    fn from(err: serde_json::Error) -> Self {
        Self::new(err.to_string())
    }
}

impl From<JsValue> for CloudError {
    fn from(val: JsValue) -> Self {
        Self::new(js_err_to_string(&val))
    }
}

/// Extract a human-readable message from an arbitrary `JsValue`.
pub fn js_err_to_string(val: &JsValue) -> String {
    if let Some(s) = val.as_string() {
        return s;
    }
    if val.is_object() {
        if let Ok(msg) = js_sys::Reflect::get(val, &JsValue::from_str("message"))
            && let Some(s) = msg.as_string()
            && !s.is_empty()
        {
            return s;
        }
        if let Ok(err) = js_sys::Reflect::get(val, &JsValue::from_str("error_description"))
            && let Some(s) = err.as_string()
            && !s.is_empty()
        {
            return s;
        }
        if let Ok(json) = js_sys::JSON::stringify(val)
            && let Some(s) = json.as_string()
            && s != "{}"
        {
            return s;
        }
    }
    format!("{val:?}")
}

/// Current UNIX timestamp in milliseconds.
pub fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now() as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
}

/// Current UTC timestamp formatted as ISO-8601.
pub fn iso_now() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::new_0()
            .to_iso_string()
            .as_string()
            .unwrap_or_else(|| "1970-01-01T00:00:00.000Z".to_string())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        unix_ms_to_iso(now_ms())
    }
}

/// Parse an ISO-8601 timestamp into UNIX milliseconds (returns 0 on failure).
pub fn parse_iso_ms(iso: &str) -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        let ms = js_sys::Date::parse(iso);
        if ms.is_nan() || ms < 0.0 {
            0
        } else {
            ms as u64
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        parse_iso_ms_pure(iso).unwrap_or(0)
    }
}

/// Format UNIX milliseconds as an ISO-8601 UTC string (`YYYY-MM-DDTHH:MM:SS.sssZ`).
pub fn unix_ms_to_iso(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let millis = ms % 1000;
    let days = secs.div_euclid(86_400);
    let rem_secs = secs.rem_euclid(86_400);
    let hour = rem_secs / 3600;
    let min = (rem_secs % 3600) / 60;
    let sec = rem_secs % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

#[cfg(any(not(target_arch = "wasm32"), test))]
pub(crate) fn parse_iso_ms_pure(iso: &str) -> Option<u64> {
    let s = iso.trim();
    if s.len() < 19 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b' ') {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    let hour: i64 = s.get(11..13)?.parse().ok()?;
    let min: i64 = s.get(14..16)?.parse().ok()?;
    let sec: i64 = s.get(17..19)?.parse().ok()?;

    let mut millis: i64 = 0;
    let rest = &s[19..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits: String = after_dot
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        if !digits.is_empty() {
            let mut padded = digits;
            while padded.len() < 3 {
                padded.push('0');
            }
            millis = padded[..3].parse().ok()?;
        }
    }

    let days = days_from_civil(year, month, day);
    let total_secs = days * 86_400 + hour * 3600 + min * 60 + sec;
    if total_secs < 0 {
        return None;
    }
    Some((total_secs as u64) * 1000 + (millis as u64))
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unix_ms_to_iso_roundtrips_with_parse_iso_ms_pure() {
        for ms in [0_u64, 1_700_000_000_123, 1_798_387_525_999] {
            let iso = unix_ms_to_iso(ms);
            assert_eq!(parse_iso_ms_pure(&iso), Some(ms), "iso={iso}");
        }
    }
}
