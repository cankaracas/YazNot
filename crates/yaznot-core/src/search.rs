//! Turkish-aware note search index and 90-char preview snippet builder (`Ctrl+K` / `Ctrl+F`).

use serde::{Deserialize, Serialize};

use crate::text::tr_lower;

#[derive(Debug, Clone, Deserialize)]
pub struct SearchInputItem {
    #[serde(rename = "sectionId")]
    pub section_id: String,
    #[serde(rename = "groupId")]
    pub group_id: Option<String>,
    #[serde(rename = "itemId")]
    pub item_id: String,
    pub title: String,
    #[serde(rename = "sectionName")]
    pub section_name: String,
    #[serde(rename = "groupName")]
    pub group_name: String,
    pub icon: String,
    pub text: String,
}

#[derive(Debug, Clone)]
struct IndexedEntry {
    item: SearchInputItem,
    hay_lower: String,
    text_lower: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SearchMatch {
    pub index: usize,
    pub preview: String,
}

#[derive(Debug, Clone)]
pub struct SearchIndex {
    entries: Vec<IndexedEntry>,
}

impl SearchIndex {
    pub fn new(items: Vec<SearchInputItem>) -> Self {
        let entries = items
            .into_iter()
            .map(|item| {
                let text_lower = tr_lower(&item.text);
                let title_lower = tr_lower(&item.title);
                let section_lower = tr_lower(&item.section_name);
                let mut hay_lower = String::with_capacity(
                    title_lower.len() + text_lower.len() + section_lower.len() + 2,
                );
                hay_lower.push_str(&title_lower);
                hay_lower.push(' ');
                hay_lower.push_str(&text_lower);
                hay_lower.push(' ');
                hay_lower.push_str(&section_lower);
                IndexedEntry {
                    item,
                    hay_lower,
                    text_lower,
                }
            })
            .collect();
        Self { entries }
    }

    /// Filter indexed notes by Turkish case-insensitive substring query and build preview snippets.
    pub fn query(&self, raw_query: &str, limit: usize) -> Vec<SearchMatch> {
        let q = tr_lower(raw_query);
        let mut results = Vec::new();
        for (idx, entry) in self.entries.iter().enumerate() {
            if !q.is_empty() && !entry.hay_lower.contains(&q) {
                continue;
            }
            let preview = if !q.is_empty() && !entry.item.text.is_empty() {
                build_preview(&entry.item.text, &entry.text_lower, &q)
            } else {
                String::new()
            };
            results.push(SearchMatch {
                index: idx,
                preview,
            });
            if results.len() >= limit {
                break;
            }
        }
        results
    }
}

fn build_preview(text: &str, text_lower: &str, query_lower: &str) -> String {
    let Some(byte_pos) = text_lower.find(query_lower) else {
        return String::new();
    };
    let char_idx = text_lower[..byte_pos].chars().count();
    let start = char_idx.saturating_sub(30);
    let mut iter = text.chars().skip(start);
    let mut out = String::with_capacity(100);
    if start > 0 {
        out.push('…');
    }
    for _ in 0..90 {
        if let Some(ch) = iter.next() {
            out.push(ch);
        } else {
            return out;
        }
    }
    if iter.next().is_some() {
        out.push('…');
    }
    out
}
