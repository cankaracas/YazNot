//! Embedded bilingual user guide parser & A4 print HTML generator (zero static PDF bloat).

use std::collections::HashMap;

use crate::i18n::Lang;
use crate::markdown::{LineJoinMode, markdown_to_html};
use crate::text::{escape_html_simple, slugify};

const GUIDE_TR_MD: &str = include_str!("../../../docs/USER-GUIDE.tr.md");
const GUIDE_EN_MD: &str = include_str!("../../../docs/USER-GUIDE.md");

#[derive(Debug, Clone)]
pub struct GuideSection {
    pub id: String,
    pub title: String,
    pub html: String,
}

pub fn parse_guide(lang: Lang) -> Vec<GuideSection> {
    let (md, intro_title) = match lang {
        Lang::Tr => (GUIDE_TR_MD, "Hoş geldiniz"),
        Lang::En => (GUIDE_EN_MD, "Welcome"),
    };

    let normalized = md.replace("\r\n", "\n").replace('\r', "\n");
    let mut intro: Vec<&str> = Vec::new();
    let mut raw_sections: Vec<(String, Vec<&str>)> = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;

    for line in normalized.split('\n') {
        if line.starts_with("# ") {
            continue;
        }
        if let Some(title) = line.strip_prefix("## ") {
            if let Some(sec) = current.take() {
                raw_sections.push(sec);
            }
            current = Some((title.trim().to_string(), Vec::new()));
            continue;
        }
        if let Some((_, ref mut lines)) = current {
            lines.push(line);
        } else {
            intro.push(line);
        }
    }
    if let Some(sec) = current {
        raw_sections.push(sec);
    }

    let mut out = Vec::new();
    let intro_html = clean_hr(&markdown_to_html(&intro.join("\n"), LineJoinMode::Space));
    if !intro_html.is_empty() {
        out.push(GuideSection {
            id: "welcome".to_string(),
            title: intro_title.to_string(),
            html: intro_html,
        });
    }

    let mut used: HashMap<String, usize> = HashMap::new();
    for (title, lines) in raw_sections {
        let html = clean_hr(&markdown_to_html(&lines.join("\n"), LineJoinMode::Space));
        if html.is_empty() {
            continue;
        }
        let base = slugify(&title);
        let id = match used.get_mut(&base) {
            Some(c) => {
                *c += 1;
                format!("{base}-{c}")
            }
            None => {
                used.insert(base.clone(), 1);
                base
            }
        };
        out.push(GuideSection { id, title, html });
    }
    out
}

fn clean_hr(html: &str) -> String {
    let mut s = html.trim();
    while let Some(rest) = s.strip_prefix("<hr>") {
        s = rest.trim();
    }
    while let Some(rest) = s.strip_suffix("<hr>") {
        s = rest.trim();
    }
    s.to_string()
}

pub fn build_guide_print_html(lang: Lang, logo_data_url: &str) -> String {
    let sections = parse_guide(lang);
    let (doc_title, tagline, sub, desc, toc_title, toc_intro, badge) = match lang {
        Lang::Tr => (
            "YazNot 1.0 — Kullanım Kılavuzu",
            "Sakin ve çevrimdışı not defteri",
            "Kullanım Kılavuzu",
            "Bölümler, zengin metin editörü, cihazda çalışan sesten metne, anlık arama, okuma modu, yedekleme ve paylaşım.",
            "İçindekiler",
            "Bu kılavuza uygulamanın her ekranında sağ alt köşedeki ? düğmesinden çevrimdışı olarak da ulaşabilirsiniz.",
            "SÜRÜM 1.0",
        ),
        Lang::En => (
            "YazNot 1.0 — User Guide",
            "Calm, offline-first notebook",
            "User Guide",
            "Sections, rich-text editing, on-device speech-to-text, instant search, reader mode, backups, and sharing.",
            "Contents",
            "You can open this same guide offline anytime inside the app via the ? button in the bottom-right corner.",
            "VERSION 1.0",
        ),
    };

    let toc: String = sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            format!(
                "<li><span class=\"toc-num\">{:02}</span><span class=\"toc-title\">{}</span></li>",
                i + 1,
                escape_html_simple(&s.title)
            )
        })
        .collect();

    let body: String = sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            format!(
                "<section class=\"chapter{}\"><h2><span class=\"chapter-num\">{:02}</span>{}</h2>{}</section>",
                if i == 0 { " first" } else { "" },
                i + 1,
                escape_html_simple(&s.title),
                s.html
            )
        })
        .collect::<Vec<_>>()
        .join("\n");

    let logo_img = if logo_data_url.is_empty() {
        String::new()
    } else {
        format!(
            "<img class=\"cover-mark\" src=\"{}\" alt=\"\">",
            escape_html_simple(logo_data_url)
        )
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="{code}"><head><meta charset="utf-8"><title>{doc_title}</title>
<style>
  @page {{ size: A4; margin: 0; }}
  * {{ box-sizing: border-box; }}
  html, body {{ margin: 0; padding: 0; background: #fff; font-family: "Segoe UI", Arial, sans-serif; color: #26231e; font-size: 10.5pt; line-height: 1.68; -webkit-print-color-adjust: exact; print-color-adjust: exact; }}
  .cover {{ height: 297mm; padding: 28mm 20mm 20mm; display: flex; flex-direction: column; justify-content: space-between; background: #111112; color: #f3eee6; page-break-after: always; }}
  .cover-top {{ display: flex; align-items: center; gap: 12px; }}
  .cover-mark {{ width: 46px; height: 46px; }}
  .cover-brand {{ font-size: 12pt; font-weight: 700; }}
  .cover-brand small {{ display: block; font-size: 8pt; letter-spacing: 0.16em; color: #9f9486; text-transform: uppercase; }}
  .cover h1 {{ margin: 0; font-size: 40pt; color: #f7f2e9; }}
  .cover h1 span {{ color: #e36a35; }}
  .cover-sub {{ margin: 12px 0 0; font-size: 17pt; color: #c8bbab; }}
  .cover-rule {{ width: 52px; height: 3px; background: #e36a35; margin: 22px 0; }}
  .cover-desc {{ max-width: 112mm; color: #b9ad9f; font-size: 10pt; }}
  .cover-bottom {{ display: flex; justify-content: space-between; color: #8f8273; font-size: 8.5pt; }}
  .cover-badge {{ padding: 3px 9px; border: 1px solid #5a4032; border-radius: 999px; color: #e8895d; font-weight: 700; }}
  .toc-page {{ page-break-after: always; padding: 24mm 20mm 0; }}
  .toc {{ list-style: none; margin: 0; padding: 0; }}
  .toc li {{ display: flex; gap: 10px; padding: 4.2mm 0; border-bottom: 1px solid #e6ddcf; }}
  .toc-num, .chapter-num {{ color: #c45625; font-weight: 700; font-size: 9pt; }}
  .chapter {{ padding: 11mm 20mm 1mm; }}
  .chapter h2 {{ display: flex; gap: 9px; margin: 0 0 5mm; font-size: 17pt; color: #17140f; page-break-after: avoid; }}
  table {{ width: 100%; border-collapse: collapse; margin: 4mm 0; font-size: 9.5pt; }}
  th, td {{ border: 1px solid #e2d8c8; padding: 2mm 2.6mm; text-align: left; }}
  th {{ background: #f4ede1; }}
  blockquote {{ margin: 4mm 0; padding-left: 4mm; border-left: 2px solid #c45625; color: #6a6156; }}
</style></head><body>
  <section class="cover">
    <div class="cover-top">{logo_img}<div class="cover-brand">YazNot<small>{tagline}</small></div></div>
    <div><h1>Yaz<span>Not</span> 1.0</h1><p class="cover-sub">{sub}</p><div class="cover-rule"></div><p class="cover-desc">{desc}</p></div>
    <div class="cover-bottom"><span>YazNot</span><span class="cover-badge">{badge}</span></div>
  </section>
  <section class="toc-page"><h2>{toc_title}</h2><p>{toc_intro}</p><ol class="toc">{toc}</ol></section>
  {body}
</body></html>"#,
        code = lang.code(),
    )
}
