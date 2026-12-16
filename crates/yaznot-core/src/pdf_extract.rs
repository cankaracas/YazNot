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

#[cfg(test)]
mod tests {
    use super::extract_text_from_bytes;

    #[cfg(feature = "pdf")]
    fn build_minimal_pdf(text: &str) -> Vec<u8> {
        let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
        let obj1 = b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec();
        let obj2 = b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_vec();
        let obj3 = b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n".to_vec();
        let obj4 =
            b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_vec();
        let obj5 = format!(
            "5 0 obj\n<< /Length {} >>\nstream\n{}\nendstream\nendobj\n",
            stream.len(),
            stream
        )
        .into_bytes();

        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for obj in [&obj1, &obj2, &obj3, &obj4, &obj5] {
            offsets.push(pdf.len());
            pdf.extend_from_slice(obj);
        }
        let xref_offset = pdf.len();
        pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
        for off in offsets {
            pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n")
                .as_bytes(),
        );
        pdf
    }

    #[cfg(feature = "pdf")]
    #[test]
    fn extracts_text_and_rejects_corrupt_bytes() {
        let valid = build_minimal_pdf("Merhaba YazNot");
        let text = extract_text_from_bytes(&valid).expect("extract valid PDF");
        assert!(text.contains("Merhaba YazNot"));

        let err = extract_text_from_bytes(b"not a pdf").expect_err("corrupt PDF fails");
        assert!(err.contains("PDF"));
    }

    #[cfg(not(feature = "pdf"))]
    #[test]
    fn returns_disabled_error_without_pdf_feature() {
        let err = extract_text_from_bytes(b"%PDF-1.4").expect_err("disabled feature fails");
        assert!(err.contains("PDF"));
    }
}
