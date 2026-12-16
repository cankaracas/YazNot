//! Native pure-Rust PDF text extraction command for desktop imports (`extract_pdf_text`).

use tauri::WebviewWindow;

use crate::commands::require_main;

pub fn extract_text_from_bytes(bytes: &[u8]) -> Result<String, String> {
    yaznot_core::pdf_extract::extract_text_from_bytes(bytes)
}

#[tauri::command]
pub async fn extract_pdf_text(window: WebviewWindow, bytes: Vec<u8>) -> Result<String, String> {
    require_main(&window)?;
    tauri::async_runtime::spawn_blocking(move || extract_text_from_bytes(&bytes))
        .await
        .map_err(|err| format!("PDF işlenemedi: {err}"))?
}

#[cfg(test)]
mod tests {
    use super::extract_text_from_bytes;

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

    #[test]
    fn extracts_text_from_valid_pdf_bytes() {
        let pdf_bytes = build_minimal_pdf("YazNot");
        let text = extract_text_from_bytes(&pdf_bytes).expect("extract minimal PDF");
        assert!(
            text.contains("YazNot"),
            "expected 'YazNot' in extracted PDF text, got: {text:?}"
        );
    }

    #[test]
    fn rejects_invalid_pdf_bytes() {
        let err = extract_text_from_bytes(b"not a pdf").expect_err("invalid PDF should fail");
        assert!(err.contains("PDF"));
    }
}
