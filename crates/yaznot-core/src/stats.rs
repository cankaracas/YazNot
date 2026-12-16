//! Pure-Rust notebook statistics aggregator (`sections`, `groups`, `notes`, `words`, `chars`, `images`, `lastEdited`).

use std::collections::HashSet;

use serde::Serialize;
use serde_json::Value;

use crate::html::html_to_text;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotebookStats {
    pub sections: usize,
    pub hidden: usize,
    pub groups: usize,
    pub notes: usize,
    pub words: usize,
    pub chars: usize,
    pub images: usize,
    pub last_edited: u64,
}

fn count_img_tags(html: &str) -> usize {
    let bytes = html.as_bytes();
    let mut count = 0usize;
    let mut i = 0usize;
    while i + 4 <= bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1].eq_ignore_ascii_case(&b'i')
            && bytes[i + 2].eq_ignore_ascii_case(&b'm')
            && bytes[i + 3].eq_ignore_ascii_case(&b'g')
        {
            let after = i + 4;
            if after >= bytes.len()
                || bytes[after].is_ascii_whitespace()
                || bytes[after] == b'>'
                || bytes[after] == b'/'
            {
                count += 1;
            }
            i = after;
        } else {
            i += 1;
        }
    }
    count
}

fn add_item(item: &Value, stat: &mut NotebookStats) {
    stat.notes += 1;
    let content = item.get("content").and_then(Value::as_str).unwrap_or("");
    let text = html_to_text(content);
    if !text.is_empty() {
        stat.words += text.split(' ').filter(|w| !w.is_empty()).count();
    }
    stat.chars += text.chars().count();
    stat.images += count_img_tags(content);
    let ts = item
        .get("updatedAt")
        .and_then(Value::as_u64)
        .or_else(|| item.get("createdAt").and_then(Value::as_u64))
        .unwrap_or(0);
    if ts > stat.last_edited {
        stat.last_edited = ts;
    }
}

fn add_item_model(item: &crate::models::Item, stat: &mut NotebookStats) {
    stat.notes += 1;
    let text = html_to_text(&item.content);
    if !text.is_empty() {
        stat.words += text.split(' ').filter(|w| !w.is_empty()).count();
    }
    stat.chars += text.chars().count();
    stat.images += count_img_tags(&item.content);
    let ts = if item.updated_at > 0 {
        item.updated_at
    } else {
        item.created_at
    };
    if ts > stat.last_edited {
        stat.last_edited = ts;
    }
}

/// Compute notebook statistics directly from in-memory `Section` models without JSON serialization.
pub fn compute_stats_sections(
    sections: &[crate::models::Section],
    hidden_ids: &HashSet<String>,
) -> NotebookStats {
    let mut stat = NotebookStats::default();
    for sec in sections {
        stat.sections += 1;
        if hidden_ids.contains(&sec.id) {
            stat.hidden += 1;
        }
        if sec.structure == crate::models::SectionStructure::Grouped {
            if let Some(groups) = sec.groups.as_ref() {
                for g in groups {
                    stat.groups += 1;
                    for it in &g.items {
                        add_item_model(it, &mut stat);
                    }
                }
            }
        } else if let Some(items) = sec.items.as_ref() {
            for it in items {
                add_item_model(it, &mut stat);
            }
        }
    }
    stat
}

pub fn compute_stats(sections_val: &Value, hidden_ids: &HashSet<String>) -> NotebookStats {
    let mut stat = NotebookStats::default();
    let Some(arr) = sections_val.as_array() else {
        return stat;
    };
    for sec in arr {
        stat.sections += 1;
        if let Some(id) = sec.get("id").and_then(Value::as_str)
            && hidden_ids.contains(id)
        {
            stat.hidden += 1;
        }
        let is_grouped = sec
            .get("structure")
            .and_then(Value::as_str)
            .is_some_and(|s| s == "grouped");
        if is_grouped {
            if let Some(groups) = sec.get("groups").and_then(Value::as_array) {
                for g in groups {
                    stat.groups += 1;
                    if let Some(items) = g.get("items").and_then(Value::as_array) {
                        for it in items {
                            add_item(it, &mut stat);
                        }
                    }
                }
            }
        } else if let Some(items) = sec.get("items").and_then(Value::as_array) {
            for it in items {
                add_item(it, &mut stat);
            }
        }
    }
    stat
}

pub fn compute_stats_json(sections_json: &str, hidden_json: &str) -> Result<String, String> {
    let sections_val: Value =
        serde_json::from_str(sections_json).map_err(|e| format!("Error: {e}"))?;
    let hidden_ids: HashSet<String> = if hidden_json.trim().is_empty() {
        HashSet::new()
    } else {
        serde_json::from_str(hidden_json).map_err(|e| format!("Error: {e}"))?
    };
    let stat = compute_stats(&sections_val, &hidden_ids);
    serde_json::to_string(&stat).map_err(|e| format!("Error: {e}"))
}
