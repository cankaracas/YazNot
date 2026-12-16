//! Unified YazNot Markdown-to-HTML renderer (ADR-007) with `OnceLock`-cached `regex-lite` patterns.

use std::sync::OnceLock;

use regex_lite::{Captures, Regex};

use crate::text::escape_html_simple;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineJoinMode {
    /// Join multi-line paragraphs and blockquotes with `<br>` (`ui/app.js`).
    Br,
    /// Trim lines and join with a single space (`scripts/build-guide.mjs`).
    Space,
}

struct MdRegexes {
    code: Regex,
    img: Regex,
    img_url: Regex,
    link: Regex,
    link_url: Regex,
    strong_star: Regex,
    strong_under: Regex,
    em_star: Regex,
    em_under: Regex,
    strike: Regex,
    mark: Regex,
    placeholder: Regex,
    fenced: Regex,
    code_line: Regex,
    heading: Regex,
    heading_tail: Regex,
    hr: Regex,
    quote: Regex,
    quote_strip: Regex,
    ul: Regex,
    ol: Regex,
    cont: Regex,
    block_start: Regex,
    para_stop: Regex,
}

fn regexes() -> &'static MdRegexes {
    static RE: OnceLock<MdRegexes> = OnceLock::new();
    RE.get_or_init(|| {
        // INFALLIBLE: all patterns are compile-time string constants.
        let r = |p: &str| Regex::new(p).expect("valid static regex");
        MdRegexes {
            code: r(r"`([^`]+)`"),
            img: r(r"!\[([^\]]*)\]\(([^)\s]+)\)"),
            img_url: r(r"(?i)^(https?://|data:image/)"),
            link: r(r"\[([^\]]+)\]\(([^)\s]+)\)"),
            link_url: r(r"(?i)^(https?://|mailto:)"),
            strong_star: r(r"\*\*([^*]+)\*\*"),
            strong_under: r(r"__([^_]+)__"),
            em_star: r(r"(^|[^*])\*([^*\n]+)\*"),
            em_under: r(r"(^|[^_])_([^_\n]+)_"),
            strike: r(r"~~([^~]+)~~"),
            mark: r(r"==([^=]+)=="),
            placeholder: r(r"\u{0001}(\d+)\u{0001}"),
            fenced: r(r"(?s)```[^\n]*\n(.*?)```"),
            code_line: r(r"^\u{0000}CODE(\d+)\u{0000}$"),
            heading: r(r"^(#{1,6})\s+(.*)$"),
            heading_tail: r(r"\s+#+\s*$"),
            hr: r(r"^\s*(?:---+|\*\*\*+|___+)\s*$"),
            quote: r(r"^\s*>"),
            quote_strip: r(r"^\s*>\s?"),
            ul: r(r"^\s*[-*+]\s+(.*)$"),
            ol: r(r"^\s*\d+[.)]\s+(.*)$"),
            cont: r(r"^\s{2,}\S"),
            block_start: r(r"^\s*(?:[-*+]\s+|\d+[.)]\s+|#{1,6}\s+|>|```)"),
            para_stop: r(r"^(#{1,6}\s|>|\s*[-*+]\s+|\s*\d+[.)]\s+)"),
        }
    })
}

fn render_inline(text: &str) -> String {
    let re = regexes();
    let mut s = escape_html_simple(text);
    let mut placeholders: Vec<String> = Vec::new();

    s = re
        .code
        .replace_all(&s, |caps: &Captures<'_>| {
            let idx = placeholders.len();
            placeholders.push(format!("<code>{}</code>", &caps[1]));
            format!("\u{0001}{idx}\u{0001}")
        })
        .into_owned();

    s = re
        .img
        .replace_all(&s, |caps: &Captures<'_>| {
            let alt = &caps[1];
            let url = &caps[2];
            if !re.img_url.is_match(url)
                || url
                    .trim_start()
                    .to_ascii_lowercase()
                    .starts_with("data:image/svg")
            {
                return alt.to_string();
            }
            let idx = placeholders.len();
            placeholders.push(format!(
                "<img src=\"{}\" alt=\"{}\">",
                url.replace('"', "&quot;"),
                alt
            ));
            format!("\u{0001}{idx}\u{0001}")
        })
        .into_owned();

    s = re
        .link
        .replace_all(&s, |caps: &Captures<'_>| {
            let label = &caps[1];
            let url = &caps[2];
            if !re.link_url.is_match(url) {
                return label.to_string();
            }
            let open_idx = placeholders.len();
            placeholders.push(format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">",
                url.replace('"', "&quot;")
            ));
            format!("\u{0001}{open_idx}\u{0001}{label}</a>")
        })
        .into_owned();

    s = re
        .strong_star
        .replace_all(&s, "<strong>$1</strong>")
        .into_owned();
    s = re
        .strong_under
        .replace_all(&s, "<strong>$1</strong>")
        .into_owned();
    s = re.em_star.replace_all(&s, "${1}<em>${2}</em>").into_owned();
    s = re
        .em_under
        .replace_all(&s, "${1}<em>${2}</em>")
        .into_owned();
    s = re.strike.replace_all(&s, "<s>$1</s>").into_owned();
    s = re.mark.replace_all(&s, "<mark>$1</mark>").into_owned();

    // Restore placeholders (two passes in case an inline code or image sat inside a link label).
    for _ in 0..2 {
        if !s.contains('\u{0001}') {
            break;
        }
        s = re
            .placeholder
            .replace_all(&s, |caps: &Captures<'_>| {
                caps[1]
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| placeholders.get(n))
                    .cloned()
                    .unwrap_or_default()
            })
            .into_owned();
    }

    s
}

fn is_table_sep(line: &str) -> bool {
    line.contains('|')
        && line.contains('-')
        && line
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, ':' | '|' | '-'))
}

fn split_row(line: &str) -> Vec<String> {
    let s = line.trim_start().strip_prefix('|').unwrap_or(line);
    let s = s.trim_end().strip_suffix('|').unwrap_or(s);
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn render_table(head: &[String], rows: &[Vec<String>]) -> String {
    let mut html = String::from("<table><thead><tr>");
    for c in head {
        html.push_str("<th>");
        html.push_str(&render_inline(c));
        html.push_str("</th>");
    }
    html.push_str("</tr></thead><tbody>");
    for r in rows {
        html.push_str("<tr>");
        for idx in 0..head.len() {
            html.push_str("<td>");
            let cell = r.get(idx).map(String::as_str).unwrap_or("");
            html.push_str(&render_inline(cell));
            html.push_str("</td>");
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table>");
    html
}

pub fn markdown_to_html(md: &str, mode: LineJoinMode) -> String {
    let re = regexes();
    let mut src = String::with_capacity(md.len());
    let mut chars = md.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            src.push('\n');
        } else if ch != '\u{0000}' && ch != '\u{0001}' {
            src.push(ch);
        }
    }

    let mut code_blocks: Vec<String> = Vec::new();
    src = re
        .fenced
        .replace_all(&src, |caps: &Captures<'_>| {
            let code = caps[1].strip_suffix('\n').unwrap_or(&caps[1]);
            let idx = code_blocks.len();
            code_blocks.push(format!(
                "<pre><code>{}</code></pre>",
                escape_html_simple(code)
            ));
            format!("\n\u{0000}CODE{idx}\u{0000}\n")
        })
        .into_owned();

    let lines: Vec<&str> = src.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if let Some(caps) = re.code_line.captures(line.trim()) {
            let block = caps[1]
                .parse::<usize>()
                .ok()
                .and_then(|n| code_blocks.get(n))
                .cloned()
                .unwrap_or_default();
            out.push(block);
            i += 1;
            continue;
        }
        if let Some(caps) = re.heading.captures(line) {
            let lvl = caps[1].len().min(3);
            let inner = re.heading_tail.replace(&caps[2], "");
            out.push(format!("<h{lvl}>{}</h{lvl}>", render_inline(&inner)));
            i += 1;
            continue;
        }
        if re.hr.is_match(line) {
            out.push("<hr>".to_string());
            i += 1;
            continue;
        }
        if re.quote.is_match(line) {
            let mut quote: Vec<String> = Vec::new();
            while i < lines.len() && re.quote.is_match(lines[i]) {
                quote.push(re.quote_strip.replace(lines[i], "").into_owned());
                i += 1;
            }
            let joined = match mode {
                LineJoinMode::Space => quote
                    .iter()
                    .map(|l| render_inline(l).trim().to_string())
                    .collect::<Vec<_>>()
                    .join(" "),
                LineJoinMode::Br => quote
                    .iter()
                    .map(|l| render_inline(l))
                    .collect::<Vec<_>>()
                    .join("<br>"),
            };
            out.push(format!("<blockquote>{joined}</blockquote>"));
            continue;
        }
        if re.ul.is_match(line) {
            let mut items: Vec<String> = Vec::new();
            while i < lines.len() {
                if let Some(caps) = re.ul.captures(lines[i]) {
                    items.push(caps[1].to_string());
                    i += 1;
                    continue;
                }
                if !items.is_empty()
                    && re.cont.is_match(lines[i])
                    && !re.block_start.is_match(lines[i])
                {
                    if let Some(last) = items.last_mut() {
                        last.push(' ');
                        last.push_str(lines[i].trim());
                    }
                    i += 1;
                    continue;
                }
                break;
            }
            let body: String = items
                .iter()
                .map(|t| format!("<li>{}</li>", render_inline(t)))
                .collect();
            out.push(format!("<ul>{body}</ul>"));
            continue;
        }
        if re.ol.is_match(line) {
            let mut items: Vec<String> = Vec::new();
            while i < lines.len() {
                if let Some(caps) = re.ol.captures(lines[i]) {
                    items.push(caps[1].to_string());
                    i += 1;
                    continue;
                }
                if !items.is_empty()
                    && re.cont.is_match(lines[i])
                    && !re.block_start.is_match(lines[i])
                {
                    if let Some(last) = items.last_mut() {
                        last.push(' ');
                        last.push_str(lines[i].trim());
                    }
                    i += 1;
                    continue;
                }
                break;
            }
            let body: String = items
                .iter()
                .map(|t| format!("<li>{}</li>", render_inline(t)))
                .collect();
            out.push(format!("<ol>{body}</ol>"));
            continue;
        }
        if line.contains('|') && i + 1 < lines.len() && is_table_sep(lines[i + 1]) {
            let head = split_row(line);
            let mut rows: Vec<Vec<String>> = Vec::new();
            i += 2;
            while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                rows.push(split_row(lines[i]));
                i += 1;
            }
            out.push(render_table(&head, &rows));
            continue;
        }

        let mut para = vec![line];
        i += 1;
        while i < lines.len()
            && !lines[i].trim().is_empty()
            && !re.para_stop.is_match(lines[i])
            && !re.code_line.is_match(lines[i].trim())
            && !re.hr.is_match(lines[i])
            && !(lines[i].contains('|') && i + 1 < lines.len() && is_table_sep(lines[i + 1]))
        {
            para.push(lines[i]);
            i += 1;
        }
        let joined = match mode {
            LineJoinMode::Space => para
                .iter()
                .map(|l| render_inline(l).trim().to_string())
                .collect::<Vec<_>>()
                .join(" "),
            LineJoinMode::Br => para
                .iter()
                .map(|l| render_inline(l))
                .collect::<Vec<_>>()
                .join("<br>"),
        };
        out.push(format!("<p>{joined}</p>"));
    }

    out.join("\n")
}
