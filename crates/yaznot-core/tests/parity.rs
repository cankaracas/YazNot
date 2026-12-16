//! Parity & security unit tests for `yaznot-text-core`.

use yaznot_core::data::normalize_sections_json;
use yaznot_core::html::{
    count_words_in_html, html_to_markdown, html_to_plain_text, html_to_text, sanitize_html,
};
use yaznot_core::markdown::{LineJoinMode, markdown_to_html};
use yaznot_core::search::{SearchIndex, SearchInputItem};
use yaznot_core::stats::compute_stats_json;
use yaznot_core::text::{escape_html, quick_hash, sanitize_file_name, slugify, tr_lower};
use yaznot_core::trash::{merge_sections_json, prune_expired_trash_json};

#[test]
fn turkish_case_and_slugify() {
    assert_eq!(tr_lower("İSTANBUL IĞDIR ŞİİR"), "istanbul ığdır şiir");
    assert_eq!(tr_lower("İçindekiler"), "içindekiler");
    assert_eq!(
        slugify("Kullanım Kılavuzu & Başlangıç"),
        "kullanim-kilavuzu-baslangic"
    );
    assert_eq!(slugify("İğneada — Şile"), "igneada-sile");
    assert_eq!(slugify("!!!"), "section");
}

#[test]
fn sanitize_html_blocks_xss_and_keeps_safe_markup() {
    let dirty = r#"<p onclick="alert(1)">merhaba</p><script>alert(2)</script><img src=x onerror="alert(3)">"#;
    let clean = sanitize_html(dirty);
    assert!(!clean.contains("<script"));
    assert!(!clean.contains("onclick"));
    assert!(!clean.contains("onerror"));
    assert!(clean.contains("<p>merhaba</p>"));

    let bad_link = sanitize_html(r#"<a href="javascript:alert(1)">x</a>"#);
    assert!(!bad_link.contains("javascript:"));
    assert!(bad_link.contains("<a>x</a>"));

    let good_link = sanitize_html(r#"<a href="https://example.com">x</a>"#);
    assert!(good_link.contains(r#"href="https://example.com""#));
    assert!(good_link.contains(r#"rel="noopener noreferrer""#));
}

#[test]
fn markdown_and_html_roundtrip_parity() {
    let md = "# Başlık\n\n- bir\n- iki\n\n| A | B |\n| --- | --- |\n| 1 | 2 |";
    let html = markdown_to_html(md, LineJoinMode::Br);
    assert!(html.starts_with("<h1>Başlık</h1>"));
    assert!(html.contains("<li>bir</li>"));
    assert!(html.contains("<table><thead><tr><th>A</th><th>B</th></tr></thead>"));

    assert!(!markdown_to_html("<img src=x onerror=alert(1)>", LineJoinMode::Br).contains("<img"));
    assert!(
        !markdown_to_html("[x](javascript:alert(1))", LineJoinMode::Br).contains("javascript:")
    );

    let out_md = html_to_markdown("<h2>Başlık</h2><ul><li>bir</li><li>iki</li></ul>");
    assert!(out_md.starts_with("## Başlık"));
    assert!(out_md.contains("- bir\n- iki"));

    assert_eq!(html_to_text("<p>a</p><p>b</p>"), "a b");
    assert_eq!(count_words_in_html("<p>bir iki üç</p>"), 3);
    assert_eq!(
        html_to_plain_text("<p>birinci</p><p>ikinci</p>"),
        "birinci\nikinci"
    );
    assert_eq!(escape_html("a&b<'\"c>"), "a&amp;b&lt;&#39;&quot;c&gt;");
}

#[test]
fn filename_hash_search_and_normalize() {
    assert_eq!(sanitize_file_name("Not: 1/2*3?"), "Not- 1-2-3-");
    assert_eq!(sanitize_file_name("   "), "belge");
    assert_eq!(quick_hash(""), "45h:0");

    let idx = SearchIndex::new(vec![
        SearchInputItem {
            section_id: "s1".into(),
            group_id: None,
            item_id: "i1".into(),
            title: "İstanbul Gezisi".into(),
            section_name: "Notlar".into(),
            group_name: String::new(),
            icon: "📁".into(),
            text: "Boğaz kıyısında güzel bir yürüyüş yaptık.".into(),
        },
        SearchInputItem {
            section_id: "s1".into(),
            group_id: None,
            item_id: "i2".into(),
            title: "Iğdır Notu".into(),
            section_name: "Notlar".into(),
            group_name: String::new(),
            icon: "📁".into(),
            text: "Ağrı dağı manzarası.".into(),
        },
    ]);
    let m1 = idx.query("istanbul", 40);
    assert_eq!(m1.len(), 1);
    assert_eq!(m1[0].index, 0);
    let m2 = idx.query("ığdır", 40);
    assert_eq!(m2.len(), 1);
    assert_eq!(m2[0].index, 1);

    let norm = normalize_sections_json(r#"[{"id":"s1","name":"Test","items":[{"id":"i1"}]}]"#)
        .expect("normalize");
    let v: serde_json::Value = serde_json::from_str(&norm).expect("parse");
    assert_eq!(v[0]["type"], "list");
    assert_eq!(v[0]["icon"], "📁");
    assert_eq!(v[0]["structure"], "flat");
    assert_eq!(v[0]["items"][0]["title"], "Başlıksız");
}

#[test]
fn stats_trash_prune_and_backup_merge() {
    let sections = r#"[
        {"id":"s1","name":"Ders","structure":"flat","items":[
            {"id":"i1","title":"A","content":"<p>bir iki üç</p><img src=\"x\">","updatedAt":1000}
        ]},
        {"id":"s2","name":"Gizli","structure":"grouped","groups":[
            {"id":"g1","items":[{"id":"i2","title":"B","content":"<p>dört</p>","updatedAt":2000}]}
        ]}
    ]"#;
    let stat_json = compute_stats_json(sections, r#"["s2"]"#).expect("stats");
    let stat: serde_json::Value = serde_json::from_str(&stat_json).expect("parse stats");
    assert_eq!(stat["sections"], 2);
    assert_eq!(stat["hidden"], 1);
    assert_eq!(stat["groups"], 1);
    assert_eq!(stat["notes"], 2);
    assert_eq!(stat["words"], 4);
    assert_eq!(stat["images"], 1);
    assert_eq!(stat["lastEdited"], 2000);

    let pruned = prune_expired_trash_json(
        r#"[{"id":"old","deletedAt":100},{"id":"new","deletedAt":500}]"#,
        300,
    )
    .expect("prune");
    let p: serde_json::Value = serde_json::from_str(&pruned).expect("parse pruned");
    assert_eq!(p.as_array().unwrap().len(), 1);
    assert_eq!(p[0]["id"], "new");

    let merged = merge_sections_json(
        r#"[{"id":"s1","name":"Ders","items":[{"id":"i1"}]}]"#,
        r#"[{"id":"s1","name":"Ders","items":[{"id":"i1"}]}]"#,
    )
    .expect("merge");
    let m: serde_json::Value = serde_json::from_str(&merged).expect("parse merged");
    assert_eq!(m.as_array().unwrap().len(), 2);
    assert_eq!(m[1]["name"], "Ders (2)");
    assert_ne!(m[1]["id"], "s1");
    assert_ne!(m[1]["items"][0]["id"], "i1");
}

#[test]
fn markdown_multiple_links_underscores_and_control_placeholders() {
    let md = "See [first](https://example.com/a_b_c) and [second](https://example.com/d_e_f).";
    let html = markdown_to_html(md, LineJoinMode::Br);
    assert!(html.contains(
        r#"<a href="https://example.com/a_b_c" target="_blank" rel="noopener noreferrer">first</a>"#
    ));
    assert!(html.contains(r#"<a href="https://example.com/d_e_f" target="_blank" rel="noopener noreferrer">second</a>"#));
    assert!(!html.contains("<em>"));

    // Inline formatting inside link text and code spans still works.
    let rich = "[**bold** `code_x`](https://example.com/path_1) _italic_";
    let rich_html = markdown_to_html(rich, LineJoinMode::Br);
    assert!(rich_html.contains("<strong>bold</strong>"));
    assert!(rich_html.contains("<code>code_x</code>"));
    assert!(rich_html.contains("<em>italic</em>"));
    assert!(rich_html.contains(r#"href="https://example.com/path_1""#));

    // Embedded \u{0001} in user input must not inject code placeholders.
    let spoof = "`secret` and \u{0001}0\u{0001}";
    let spoof_html = markdown_to_html(spoof, LineJoinMode::Br);
    assert_eq!(spoof_html.matches("<code>secret</code>").count(), 1);
    assert!(!spoof_html.contains('\u{0001}'));

    // SVG data URL images rejected in markdown.
    let svg_md = "![alt](data:image/svg+xml;base64,PHN2Zz4=)";
    assert!(!markdown_to_html(svg_md, LineJoinMode::Br).contains("<img"));
}

#[test]
fn html_deep_nesting_xss_and_text_extraction_hardening() {
    // 5000 nested divs must not stack-overflow sanitize, plain text, or markdown conversion.
    let mut deep = String::with_capacity(5000 * 11 + 8);
    for _ in 0..5000 {
        deep.push_str("<div>");
    }
    deep.push_str("ok");
    for _ in 0..5000 {
        deep.push_str("</div>");
    }
    assert!(sanitize_html(&deep).contains("ok"));
    assert_eq!(html_to_plain_text(&deep), "ok");
    assert_eq!(html_to_markdown(&deep), "ok");

    // Reject data:image/svg+xml and strip href/src on non-a/img tags.
    let dirty = r#"<img src="data:image/svg+xml;base64,PHN2Zz4=" alt="x"><p href="https://a.com" src="https://b.com">hi</p>"#;
    let clean = sanitize_html(dirty);
    assert!(!clean.contains("svg+xml"));
    assert!(!clean.contains("href="));
    assert!(!clean.contains("src="));
    assert!(clean.contains("<p>hi</p>"));

    // html_to_text skips <script>/<style> bodies and handles quoted '>' inside attributes.
    let with_noise = r#"<style>body{color:red}</style><script>alert(1)</script><img alt="a > b" src="x"><p>Merhaba</p>"#;
    assert_eq!(html_to_text(with_noise), "Merhaba");
    assert_eq!(count_words_in_html(with_noise), 1);
}

#[test]
fn filename_sanitization_rejects_traversal_control_and_reserved() {
    assert_eq!(sanitize_file_name(".."), "belge");
    assert_eq!(sanitize_file_name("..."), "belge");
    assert_eq!(sanitize_file_name("CON"), "_CON");
    assert_eq!(sanitize_file_name("nul.txt"), "_nul.txt");
    assert_eq!(sanitize_file_name("com1"), "_com1");
    assert_eq!(sanitize_file_name("hello\x00world."), "hello-world");
    assert_eq!(sanitize_file_name("..hidden.."), "hidden");
}

#[test]
fn guide_parses_bilingual_and_renders_print_html() {
    use yaznot_core::guide::{build_guide_print_html, parse_guide};
    use yaznot_core::i18n::Lang;

    let tr = parse_guide(Lang::Tr);
    let en = parse_guide(Lang::En);
    assert!(!tr.is_empty());
    assert!(!en.is_empty());

    let html_tr = build_guide_print_html(Lang::Tr, "");
    let html_en = build_guide_print_html(Lang::En, "data:image/png;base64,AA==");
    assert!(html_tr.contains("YazNot 1.0"));
    assert!(html_en.contains("<img class=\"cover-mark\""));
}

#[test]
fn settings_font_size_clamps_without_u16_wrap() {
    use yaznot_core::models::Settings;

    let s: Settings = serde_json::from_str(r#"{"fontSize": 65536, "lineHeight": 70000}"#)
        .expect("settings parse");
    assert_eq!(s.font_size, 24);
    assert_eq!(s.line_height, 220);
}
