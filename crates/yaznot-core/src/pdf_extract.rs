//! Pure-Rust PDF text extraction shared by Desktop and Web/PWA (`lopdf`).

#[cfg(feature = "pdf")]
pub fn extract_text_from_bytes(bytes: &[u8]) -> Result<String, String> {
    let doc = lopdf::Document::load_mem(bytes).map_err(|e| format!("PDF okunamadı: {e}"))?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    if pages.is_empty() {
        return Ok(String::new());
    }
    let mut parts: Vec<String> = Vec::with_capacity(pages.len());
    for page_num in pages {
        if let Ok(text) = doc.extract_text(&[page_num]) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
    }
    Ok(parts.join("\n\n"))
}

#[cfg(not(feature = "pdf"))]
pub fn extract_text_from_bytes(_bytes: &[u8]) -> Result<String, String> {
    Err("PDF özelliği derlenmedi".to_string())
}
