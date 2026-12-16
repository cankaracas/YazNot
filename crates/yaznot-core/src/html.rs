//! Lightweight pure-Rust HTML tokenizer, allowlist sanitizer, and HTML -> PlainText / Markdown converters.
//!
//! Designed per `rust/research/html-parser.md` to keep WASM size tiny while matching `ui/app.js`.

use crate::text::{collapse_whitespace, escape_html_simple};

const ALLOWED_TAGS: &[&str] = &[
    "p",
    "div",
    "br",
    "b",
    "strong",
    "i",
    "em",
    "u",
    "s",
    "strike",
    "h1",
    "h2",
    "h3",
    "ul",
    "ol",
    "li",
    "blockquote",
    "a",
    "img",
    "code",
    "pre",
    "mark",
    "span",
    "hr",
    "sub",
    "sup",
    "table",
    "thead",
    "tbody",
    "tr",
    "td",
    "th",
];

const VOID_TAGS: &[&str] = &["br", "hr", "img"];

const DROP_CONTENT_TAGS: &[&str] = &["script", "style", "iframe", "object", "embed"];

const MAX_DOM_DEPTH: usize = 128;

#[derive(Debug, Clone)]
enum Node {
    Text(String),
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
        children: Vec<Node>,
    },
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(semi_rel) = bytes[i..].iter().position(|&b| b == b';')
            && semi_rel <= 12
        {
            let entity = &s[i + 1..i + semi_rel];
            let decoded: Option<char> = match entity.to_ascii_lowercase().as_str() {
                "nbsp" => Some(' '),
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" | "#x27" => Some('\''),
                other => {
                    if let Some(hex) = other.strip_prefix("#x") {
                        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                    } else if let Some(dec) = other.strip_prefix('#') {
                        dec.parse::<u32>().ok().and_then(char::from_u32)
                    } else {
                        None
                    }
                }
            };
            if let Some(ch) = decoded {
                out.push(ch);
                i += semi_rel + 1;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let mut attrs = Vec::new();
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'/' {
            break;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = raw[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let val = if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let vstart = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                let v = decode_entities(&raw[vstart..i]);
                if i < bytes.len() {
                    i += 1;
                }
                v
            } else {
                let vstart = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
                    i += 1;
                }
                decode_entities(&raw[vstart..i])
            }
        } else {
            String::new()
        };
        if !name.is_empty() {
            attrs.push((name, val));
        }
    }
    attrs
}

fn find_tag_end(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            None => {}
        }
        i += 1;
    }
    None
}

type OpenElement = (String, Vec<(String, String)>, Vec<Node>);

fn parse_html_nodes(html: &str) -> Vec<Node> {
    let mut stack: Vec<OpenElement> = vec![(String::new(), Vec::new(), Vec::new())];
    let mut i = 0usize;
    let bytes = html.as_bytes();

    while i < bytes.len() {
        if bytes[i] == b'<' {
            // HTML comment
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i = i + 4 + end + 3;
                } else {
                    break;
                }
                continue;
            }
            if let Some(gt) = find_tag_end(html, i + 1) {
                let inner = html[i + 1..gt].trim();
                i = gt + 1;
                if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
                    continue;
                }
                if let Some(close_raw) = inner.strip_prefix('/') {
                    let close_tag = close_raw
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if let Some(pos) = stack
                        .iter()
                        .rposition(|(t, _, _)| !t.is_empty() && t == &close_tag)
                    {
                        while stack.len() > pos {
                            if let Some((tag, attrs, children)) = stack.pop()
                                && let Some(parent) = stack.last_mut()
                            {
                                parent.2.push(Node::Element {
                                    tag,
                                    attrs,
                                    children,
                                });
                            }
                        }
                    }
                    continue;
                }
                let self_closing = inner.ends_with('/');
                let body = inner.trim_end_matches('/').trim();
                let mut split_idx = body.len();
                for (idx, ch) in body.char_indices() {
                    if ch.is_whitespace() {
                        split_idx = idx;
                        break;
                    }
                }
                let tag = body[..split_idx].to_ascii_lowercase();
                let attr_str = &body[split_idx..];
                let attrs = parse_attrs(attr_str);

                // For raw-text dangerous tags like <script>/<style>, skip until closing tag.
                // Note: even `<script/>` is not void in HTML5, so always drop raw content for these tags.
                if DROP_CONTENT_TAGS.contains(&tag.as_str()) {
                    if !self_closing {
                        let close_pat = format!("</{tag}");
                        let lower_rest = html[i..].to_ascii_lowercase();
                        if let Some(rel) = lower_rest.find(&close_pat) {
                            if let Some(end_gt) = find_tag_end(html, i + rel + close_pat.len()) {
                                i = end_gt + 1;
                            } else {
                                i = html.len();
                            }
                        } else {
                            i = html.len();
                        }
                    }
                    continue;
                }

                if self_closing || VOID_TAGS.contains(&tag.as_str()) {
                    if let Some(parent) = stack.last_mut() {
                        parent.2.push(Node::Element {
                            tag,
                            attrs,
                            children: Vec::new(),
                        });
                    }
                } else if stack.len() <= MAX_DOM_DEPTH {
                    stack.push((tag, attrs, Vec::new()));
                }
                continue;
            }
        }
        let next_lt = bytes[i + 1..]
            .iter()
            .position(|&b| b == b'<')
            .map(|rel| i + 1 + rel)
            .unwrap_or(bytes.len());
        let text = decode_entities(&html[i..next_lt]);
        if !text.is_empty()
            && let Some(parent) = stack.last_mut()
        {
            parent.2.push(Node::Text(text));
        }
        i = next_lt;
    }

    while stack.len() > 1 {
        if let Some((tag, attrs, children)) = stack.pop()
            && let Some(parent) = stack.last_mut()
        {
            parent.2.push(Node::Element {
                tag,
                attrs,
                children,
            });
        }
    }
    stack.pop().map(|(_, _, c)| c).unwrap_or_default()
}

fn is_safe_href(url: &str) -> bool {
    let trimmed = url.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("mailto:")
        || lower.starts_with('#')
}

fn is_safe_src(url: &str) -> bool {
    let trimmed = url.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("data:image/svg") {
        return false;
    }
    lower.starts_with("data:image/")
        || lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("blob:")
}

fn clean_nodes(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Node::Text(t) => out.push(Node::Text(t)),
            Node::Element {
                tag,
                attrs,
                children,
            } => {
                if DROP_CONTENT_TAGS.contains(&tag.as_str()) {
                    continue;
                }
                let cleaned_children = clean_nodes(children);
                if !ALLOWED_TAGS.contains(&tag.as_str()) {
                    out.extend(cleaned_children);
                    continue;
                }
                let mut safe_attrs = Vec::new();
                let mut has_href = false;
                for (name, val) in attrs {
                    match name.as_str() {
                        "href" if tag == "a" => {
                            if is_safe_href(&val) {
                                has_href = true;
                                safe_attrs.push(("href".to_string(), val));
                            }
                        }
                        "src" if tag == "img" => {
                            if is_safe_src(&val) {
                                safe_attrs.push(("src".to_string(), val));
                            }
                        }
                        "alt" if tag == "img" => safe_attrs.push((name, val)),
                        "title" => safe_attrs.push((name, val)),
                        _ => {}
                    }
                }
                if tag == "a" && has_href {
                    safe_attrs.push(("target".to_string(), "_blank".to_string()));
                    safe_attrs.push(("rel".to_string(), "noopener noreferrer".to_string()));
                }
                out.push(Node::Element {
                    tag,
                    attrs: safe_attrs,
                    children: cleaned_children,
                });
            }
        }
    }
    out
}

fn serialize_nodes(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(t) => {
                for ch in t.chars() {
                    match ch {
                        '&' => out.push_str("&amp;"),
                        '<' => out.push_str("&lt;"),
                        '>' => out.push_str("&gt;"),
                        _ => out.push(ch),
                    }
                }
            }
            Node::Element {
                tag,
                attrs,
                children,
            } => {
                out.push('<');
                out.push_str(tag);
                for (name, val) in attrs {
                    out.push(' ');
                    out.push_str(name);
                    out.push_str("=\"");
                    out.push_str(&escape_html_simple(val));
                    out.push('"');
                }
                out.push('>');
                if !VOID_TAGS.contains(&tag.as_str()) {
                    serialize_nodes(children, out);
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
            }
        }
    }
}

/// Allowlist HTML sanitizer matching `ui/app.js:sanitizeHtml`.
pub fn sanitize_html(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let parsed = parse_html_nodes(html);
    let cleaned = clean_nodes(parsed);
    let mut out = String::with_capacity(html.len());
    serialize_nodes(&cleaned, &mut out);
    out
}

fn find_closing_tag_ci(html: &str, start: usize, tag: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let tag_bytes = tag.as_bytes();
    let needle_len = 2 + tag_bytes.len();
    let mut i = start;
    while i + needle_len <= bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1] == b'/'
            && bytes[i + 2..i + needle_len].eq_ignore_ascii_case(tag_bytes)
        {
            let after = i + needle_len;
            if after >= bytes.len()
                || bytes[after].is_ascii_whitespace()
                || bytes[after] == b'>'
                || bytes[after] == b'/'
            {
                return Some(find_tag_end(html, after).map_or(bytes.len(), |gt| gt + 1));
            }
        }
        i += 1;
    }
    None
}

/// Fast non-DOM HTML-to-single-line text extraction matching `ui/app.js:htmlToText`.
pub fn html_to_text(html: &str) -> String {
    if html.is_empty() {
        return String::new();
    }
    let mut stripped = String::with_capacity(html.len().min(4096));
    let bytes = html.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if html[i..].starts_with("<!--") {
                if let Some(end) = html[i + 4..].find("-->") {
                    i = i + 4 + end + 3;
                } else {
                    break;
                }
                stripped.push(' ');
                continue;
            }
            if let Some(gt) = find_tag_end(html, i + 1) {
                let inner = html[i + 1..gt].trim();
                let self_closing = inner.ends_with('/');
                let body = inner.trim_end_matches('/').trim();
                let name_end = body
                    .find(|c: char| c.is_whitespace() || c == '/')
                    .unwrap_or(body.len());
                let tag = &body[..name_end];
                i = gt + 1;
                if !self_closing
                    && DROP_CONTENT_TAGS
                        .iter()
                        .any(|&drop_tag| tag.eq_ignore_ascii_case(drop_tag))
                {
                    let lower_tag = tag.to_ascii_lowercase();
                    i = find_closing_tag_ci(html, i, &lower_tag).unwrap_or(bytes.len());
                }
                stripped.push(' ');
                continue;
            }
        }
        let next_lt = bytes[i + 1..]
            .iter()
            .position(|&b| b == b'<')
            .map(|rel| i + 1 + rel)
            .unwrap_or(bytes.len());
        stripped.push_str(&html[i..next_lt]);
        i = next_lt;
    }
    let decoded = decode_entities(&stripped);
    collapse_whitespace(&decoded).trim().to_string()
}

/// Word count matching `ui/app.js:countWordsInHtml`.
pub fn count_words_in_html(html: &str) -> usize {
    let text = html_to_text(html);
    if text.is_empty() {
        return 0;
    }
    text.split(' ').filter(|w| !w.is_empty()).count()
}

fn walk_plain_text(nodes: &[Node], out: &mut String) {
    const BLOCKS: &[&str] = &["p", "div", "h1", "h2", "h3", "li", "blockquote"];
    for node in nodes {
        match node {
            Node::Text(t) => out.push_str(t),
            Node::Element { tag, children, .. } => {
                if tag == "br" {
                    out.push('\n');
                    continue;
                }
                if tag == "img" {
                    continue;
                }
                walk_plain_text(children, out);
                if BLOCKS.contains(&tag.as_str()) {
                    out.push('\n');
                }
            }
        }
    }
}

fn collapse_triple_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut nl_run = 0usize;
    for ch in s.chars() {
        if ch == '\n' {
            nl_run += 1;
            if nl_run <= 2 {
                out.push('\n');
            }
        } else {
            nl_run = 0;
            out.push(ch);
        }
    }
    out.trim().to_string()
}

/// Block-aware HTML-to-plain-text export matching `ui/app.js:htmlToPlainText`.
pub fn html_to_plain_text(html: &str) -> String {
    let nodes = parse_html_nodes(html);
    let mut out = String::new();
    walk_plain_text(&nodes, &mut out);
    collapse_triple_newlines(&out)
}

fn attr_val<'a>(attrs: &'a [(String, String)], key: &str) -> &'a str {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

fn text_content(nodes: &[Node], out: &mut String) {
    for node in nodes {
        match node {
            Node::Text(t) => out.push_str(t),
            Node::Element { children, .. } => text_content(children, out),
        }
    }
}

fn md_inline(nodes: &[Node]) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            Node::Text(t) => out.push_str(&collapse_whitespace(t)),
            Node::Element {
                tag,
                attrs,
                children,
            } => {
                let inner = md_inline(children);
                match tag.as_str() {
                    "br" => out.push_str("  \n"),
                    "b" | "strong" => {
                        out.push_str("**");
                        out.push_str(inner.trim());
                        out.push_str("**");
                    }
                    "i" | "em" => {
                        out.push('*');
                        out.push_str(inner.trim());
                        out.push('*');
                    }
                    "s" | "strike" => {
                        out.push_str("~~");
                        out.push_str(inner.trim());
                        out.push_str("~~");
                    }
                    "mark" => {
                        out.push_str("==");
                        out.push_str(inner.trim());
                        out.push_str("==");
                    }
                    "code" => {
                        out.push('`');
                        out.push_str(&inner);
                        out.push('`');
                    }
                    "a" => {
                        out.push('[');
                        out.push_str(inner.trim());
                        out.push_str("](");
                        out.push_str(attr_val(attrs, "href"));
                        out.push(')');
                    }
                    "img" => {
                        out.push_str("![](");
                        out.push_str(attr_val(attrs, "src"));
                        out.push(')');
                    }
                    _ => out.push_str(&inner),
                }
            }
        }
    }
    out
}

fn md_blocks(nodes: &[Node]) -> String {
    let mut out: Vec<String> = Vec::new();
    for node in nodes {
        match node {
            Node::Text(t) => {
                let txt = t.trim();
                if !txt.is_empty() {
                    out.push(txt.to_string());
                }
            }
            Node::Element {
                tag,
                attrs,
                children,
            } => match tag.as_str() {
                "h1" => out.push(format!("# {}", md_inline(children).trim())),
                "h2" => out.push(format!("## {}", md_inline(children).trim())),
                "h3" => out.push(format!("### {}", md_inline(children).trim())),
                "blockquote" => {
                    let quoted = md_inline(children)
                        .trim()
                        .split('\n')
                        .map(|l| format!("> {l}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    out.push(quoted);
                }
                "pre" => {
                    let mut raw = String::new();
                    text_content(children, &mut raw);
                    let trimmed = raw.trim_end_matches('\n');
                    out.push(format!("```\n{trimmed}\n```"));
                }
                "ul" | "ol" => {
                    let mut items = Vec::new();
                    let mut idx = 0usize;
                    for child in children {
                        if let Node::Element {
                            tag: ctag,
                            children: cchildren,
                            ..
                        } = child
                            && ctag == "li"
                        {
                            let prefix = if tag == "ol" {
                                format!("{}. ", idx + 1)
                            } else {
                                "- ".to_string()
                            };
                            items.push(format!("{prefix}{}", md_inline(cchildren).trim()));
                            idx += 1;
                        }
                    }
                    if !items.is_empty() {
                        out.push(items.join("\n"));
                    }
                }
                "hr" => out.push("---".to_string()),
                "img" => out.push(format!("![]({})", attr_val(attrs, "src"))),
                "p" | "div" => {
                    let text = md_inline(children).trim().to_string();
                    if !text.is_empty() {
                        out.push(text);
                    } else {
                        let sub = md_blocks(children);
                        if !sub.is_empty() {
                            out.push(sub);
                        }
                    }
                }
                _ => {
                    let sub = md_blocks(children);
                    if !sub.is_empty() {
                        out.push(sub);
                    }
                }
            },
        }
    }
    out.join("\n\n")
}

/// HTML-to-Markdown exporter matching `ui/app.js:htmlToMarkdown`.
pub fn html_to_markdown(html: &str) -> String {
    let cleaned = clean_nodes(parse_html_nodes(html));
    collapse_triple_newlines(&md_blocks(&cleaned))
}

/// Convert plain text into `<p>` and `<br>` HTML matching `ui/app.js:textToHtml`.
pub fn text_to_html(text: &str) -> String {
    let norm = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::new();
    for block in norm.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push_str("<p>");
        let escaped = crate::text::escape_html(trimmed);
        out.push_str(&escaped.replace('\n', "<br>"));
        out.push_str("</p>");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_multibyte_turkish_and_emoji_without_panicking() {
        let cases = [
            "İçerik",
            "<p>İşte Öğrenci Şehir Çiçek Üzüm Ğ</p>",
            "<p>— “Türkçe” 📚</p>",
            "<İ",
            "İ<b",
            "İ&amp;Öğrenci",
            "<b>İçerik</b> ve <i>Şehir</i>",
        ];
        for raw in cases {
            let clean = sanitize_html(raw);
            let txt = html_to_text(raw);
            let plain = html_to_plain_text(raw);
            let md = html_to_markdown(raw);
            let wc = count_words_in_html(raw);
            assert!(!clean.is_empty() || raw.is_empty());
            let _ = (txt, plain, md, wc);
        }
        assert_eq!(
            sanitize_html("<p>İşte Öğrenci Şehir Çiçek Üzüm Ğ</p>"),
            "<p>İşte Öğrenci Şehir Çiçek Üzüm Ğ</p>"
        );
        assert_eq!(count_words_in_html("<p>İşte Öğrenci</p>"), 2);
    }
}
