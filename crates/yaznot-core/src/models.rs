//! Strongly-typed YazNot data models, structural fingerprint, legacy migration, and backup restore.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use crate::text::quick_hash;

fn de_string_or_null<'de, D>(de: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(de)?.unwrap_or_default())
}

fn de_bool_or_null<'de, D>(de: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<bool>::deserialize(de)?.unwrap_or(false))
}

fn value_to_u64(v: &Value) -> Option<u64> {
    if let Some(u) = v.as_u64() {
        Some(u)
    } else if let Some(i) = v.as_i64() {
        Some(i.max(0) as u64)
    } else if let Some(f) = v.as_f64() {
        if f.is_finite() && f >= 0.0 {
            Some(f.round() as u64)
        } else {
            Some(0)
        }
    } else if let Some(s) = v.as_str() {
        s.trim().parse::<f64>().ok().filter(|f| f.is_finite() && *f >= 0.0).map(|f| f.round() as u64)
    } else {
        None
    }
}

fn de_u64_lenient<'de, D>(de: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(de)?;
    Ok(value_to_u64(&v).unwrap_or(0))
}

fn de_usize_lenient<'de, D>(de: D) -> Result<usize, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(de)?;
    Ok(value_to_u64(&v).unwrap_or(0) as usize)
}

fn de_i64_lenient<'de, D>(de: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(de)?;
    if let Some(i) = v.as_i64() {
        Ok(i)
    } else if let Some(f) = v.as_f64() {
        Ok(if f.is_finite() { f.round() as i64 } else { -1 })
    } else {
        Ok(-1)
    }
}

fn de_vec_or_null<'de, D, T>(de: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Ok(Option::<Vec<T>>::deserialize(de)?.unwrap_or_default())
}

fn de_opt_vec_or_null<'de, D, T>(de: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<Vec<T>>::deserialize(de)
}

fn de_map_bool_or_null<'de, D>(de: D) -> Result<HashMap<String, bool>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<HashMap<String, bool>>::deserialize(de)?.unwrap_or_default())
}

fn de_structure_lenient<'de, D>(de: D) -> Result<SectionStructure, D::Error>
where
    D: Deserializer<'de>,
{
    let s = Option::<String>::deserialize(de)?.unwrap_or_default();
    Ok(if s.eq_ignore_ascii_case("grouped") {
        SectionStructure::Grouped
    } else {
        SectionStructure::Flat
    })
}

fn de_view_type_lenient<'de, D>(de: D) -> Result<ViewType, D::Error>
where
    D: Deserializer<'de>,
{
    let s = Option::<String>::deserialize(de)?.unwrap_or_default();
    Ok(if s.eq_ignore_ascii_case("grid") {
        ViewType::Grid
    } else {
        ViewType::List
    })
}

fn de_theme_lenient<'de, D>(de: D) -> Result<Theme, D::Error>
where
    D: Deserializer<'de>,
{
    let s = Option::<String>::deserialize(de)?.unwrap_or_default();
    Ok(if s.eq_ignore_ascii_case("light") {
        Theme::Light
    } else {
        Theme::Dark
    })
}

fn de_editor_width_lenient<'de, D>(de: D) -> Result<EditorWidth, D::Error>
where
    D: Deserializer<'de>,
{
    let s = Option::<String>::deserialize(de)?.unwrap_or_default();
    Ok(if s.eq_ignore_ascii_case("narrow") {
        EditorWidth::Narrow
    } else if s.eq_ignore_ascii_case("wide") {
        EditorWidth::Wide
    } else {
        EditorWidth::Normal
    })
}

fn de_font_size<'de, D>(de: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(de)?;
    Ok(value_to_u64(&v).map(|n| (n as u16).clamp(14, 24)).unwrap_or(17))
}

fn de_line_height<'de, D>(de: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(de)?;
    Ok(value_to_u64(&v).map(|n| (n as u16).clamp(140, 220)).unwrap_or(185))
}

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn generate_uid(prefix: &str, now_ms: u64) -> String {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let mixed = now_ms
        .wrapping_mul(6364136223846793005)
        .wrapping_add(seq ^ 0x9E37_79B9_7F4A_7C15);
    format!("{prefix}_{}_{}", radix36_u64(now_ms), radix36_u64(mixed & 0xFFFF_FFFF))
}

fn radix36_u64(mut n: u64) -> String {
    if n == 0 {
        return "0".to_string();
    }
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut buf = Vec::with_capacity(14);
    while n > 0 {
        buf.push(DIGITS[(n % 36) as usize]);
        n /= 36;
    }
    buf.reverse();
    String::from_utf8(buf).unwrap_or_else(|_| "0".to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SectionStructure {
    #[default]
    Flat,
    Grouped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ViewType {
    #[default]
    List,
    Grid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum EditorWidth {
    Narrow,
    #[default]
    Normal,
    Wide,
}

impl EditorWidth {
    pub const fn px(self) -> u16 {
        match self {
            Self::Narrow => 680,
            Self::Normal => 820,
            Self::Wide => 1100,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Item {
    #[serde(deserialize_with = "de_string_or_null")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_null")]
    pub title: String,
    #[serde(deserialize_with = "de_string_or_null")]
    pub content: String,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub images: Vec<String>,
    #[serde(deserialize_with = "de_u64_lenient")]
    pub created_at: u64,
    #[serde(deserialize_with = "de_u64_lenient")]
    pub updated_at: u64,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Group {
    #[serde(deserialize_with = "de_string_or_null")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_null")]
    pub name: String,
    #[serde(deserialize_with = "de_string_or_null")]
    pub icon: String,
    #[serde(deserialize_with = "de_usize_lenient")]
    pub sort_order: usize,
    #[serde(default, deserialize_with = "de_vec_or_null")]
    pub items: Vec<Item>,
    #[serde(deserialize_with = "de_u64_lenient")]
    pub created_at: u64,
    #[serde(deserialize_with = "de_u64_lenient")]
    pub updated_at: u64,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Section {
    #[serde(deserialize_with = "de_string_or_null")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_null")]
    pub name: String,
    #[serde(deserialize_with = "de_structure_lenient")]
    pub structure: SectionStructure,
    #[serde(rename = "type", deserialize_with = "de_view_type_lenient")]
    pub view_type: ViewType,
    #[serde(deserialize_with = "de_string_or_null")]
    pub icon: String,
    #[serde(deserialize_with = "de_string_or_null")]
    pub color: String,
    #[serde(deserialize_with = "de_usize_lenient")]
    pub sort_order: usize,
    #[serde(deserialize_with = "de_bool_or_null")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "de_opt_vec_or_null")]
    pub items: Option<Vec<Item>>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "de_opt_vec_or_null")]
    pub groups: Option<Vec<Group>>,
    #[serde(deserialize_with = "de_u64_lenient")]
    pub created_at: u64,
    #[serde(deserialize_with = "de_u64_lenient")]
    pub updated_at: u64,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl Section {
    pub fn ensure_normalized(&mut self, index: usize) {
        if self.icon.trim().is_empty() {
            self.icon = "📁".to_string();
        }
        if self.color.trim().is_empty() {
            self.color = "#ff6126".to_string();
        }
        if self.sort_order == 0 && index > 0 {
            self.sort_order = index;
        }
        match self.structure {
            SectionStructure::Flat => {
                let list = self.items.get_or_insert_with(Vec::new);
                for it in list.iter_mut() {
                    if it.title.is_empty() {
                        it.title = "Başlıksız".to_string();
                    }
                }
            }
            SectionStructure::Grouped => {
                let groups = self.groups.get_or_insert_with(Vec::new);
                for (gi, g) in groups.iter_mut().enumerate() {
                    if g.icon.trim().is_empty() {
                        g.icon = "📁".to_string();
                    }
                    if g.sort_order == 0 && gi > 0 {
                        g.sort_order = gi;
                    }
                    for it in g.items.iter_mut() {
                        if it.title.is_empty() {
                            it.title = "Başlıksız".to_string();
                        }
                    }
                }
            }
        }
    }

    pub fn note_count(&self) -> usize {
        match self.structure {
            SectionStructure::Flat => self.items.as_ref().map_or(0, Vec::len),
            SectionStructure::Grouped => self
                .groups
                .as_ref()
                .map_or(0, |gs| gs.iter().map(|g| g.items.len()).sum()),
        }
    }

    pub fn group_count(&self) -> usize {
        match self.structure {
            SectionStructure::Grouped => self.groups.as_ref().map_or(0, Vec::len),
            SectionStructure::Flat => 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    #[serde(deserialize_with = "de_bool_or_null")]
    pub sidebar_hidden: bool,
    #[serde(deserialize_with = "de_map_bool_or_null")]
    pub hidden_sections: HashMap<String, bool>,
    #[serde(deserialize_with = "de_theme_lenient")]
    pub theme: Theme,
    #[serde(deserialize_with = "de_font_size")]
    pub font_size: u16,
    #[serde(deserialize_with = "de_line_height")]
    pub line_height: u16,
    #[serde(deserialize_with = "de_editor_width_lenient")]
    pub editor_width: EditorWidth,
    #[serde(deserialize_with = "de_bool_or_null")]
    pub spellcheck: bool,
    #[serde(deserialize_with = "de_bool_or_null")]
    pub focus_mode: bool,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            sidebar_hidden: false,
            hidden_sections: HashMap::new(),
            theme: Theme::Dark,
            font_size: 17,
            line_height: 185,
            editor_width: EditorWidth::Normal,
            spellcheck: false,
            focus_mode: false,
            extra: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrashType {
    Section,
    Group,
    Item,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashEntry {
    #[serde(deserialize_with = "de_string_or_null")]
    pub id: String,
    #[serde(rename = "type")]
    pub entry_type: TrashType,
    #[serde(default, deserialize_with = "de_u64_lenient")]
    pub deleted_at: u64,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub section_id: Option<String>,
    #[serde(default, deserialize_with = "de_string_or_null")]
    pub section_name: String,
    #[serde(default, deserialize_with = "de_string_or_null")]
    pub section_icon: String,
    #[serde(default)]
    pub group_id: Option<String>,
    #[serde(default, deserialize_with = "de_string_or_null")]
    pub group_name: String,
    #[serde(default, deserialize_with = "de_i64_lenient")]
    pub index: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SectionsEnvelope {
    #[serde(default)]
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TrashEnvelope {
    #[serde(default)]
    pub items: Vec<TrashEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPayload {
    pub yaznot_version: String,
    pub exported_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account_uid: Option<String>,
    pub sections: Vec<Section>,
    pub settings: Settings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareRow {
    pub id: String,
    pub sender_id: String,
    pub receiver_email: String,
    pub content_type: String,
    pub content_data: Value,
    #[serde(default)]
    pub message: Option<String>,
    pub status: String,
    pub created_at: String,
}

/// Structural fingerprint matching `ui/app.js:sectionsSignature` for background sync diffing.
pub fn sections_signature(sections: &[Section]) -> String {
    let mut parts = Vec::with_capacity(sections.len());
    for s in sections {
        let items_sig = match s.structure {
            SectionStructure::Flat => s
                .items
                .as_ref()
                .map(|list| {
                    list.iter()
                        .map(|it| format!("{}:{}:{}", it.id, it.title, it.updated_at))
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default(),
            SectionStructure::Grouped => s
                .groups
                .as_ref()
                .map(|gs| {
                    gs.iter()
                        .map(|g| {
                            let isig = g
                                .items
                                .iter()
                                .map(|it| format!("{}:{}:{}", it.id, it.title, it.updated_at))
                                .collect::<Vec<_>>()
                                .join(",");
                            format!("{}[{}]", g.id, isig)
                        })
                        .collect::<Vec<_>>()
                        .join(";")
                })
                .unwrap_or_default(),
        };
        parts.push(format!(
            "{}:{}:{}:{:?}:{:?}:{}:{}:({})",
            s.id,
            s.name,
            s.icon,
            s.view_type,
            s.structure,
            s.hidden,
            s.sort_order,
            items_sig
        ));
    }
    quick_hash(&parts.join("|"))
}

pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Clone a section with fresh non-colliding IDs (used on share accept & merge restore).
pub fn clone_section_fresh(sec: &Section, now_ms: u64) -> Section {
    let mut out = sec.clone();
    out.id = generate_uid("s", now_ms);
    out.hidden = false;
    out.created_at = now_ms;
    out.updated_at = now_ms;
    if let Some(items) = out.items.as_mut() {
        for it in items.iter_mut() {
            it.id = generate_uid("i", now_ms);
        }
    }
    if let Some(groups) = out.groups.as_mut() {
        for g in groups.iter_mut() {
            g.id = generate_uid("g", now_ms);
            for it in g.items.iter_mut() {
                it.id = generate_uid("i", now_ms);
            }
        }
    }
    out
}

/// Merge or replace sections during backup restore (`ui/app.js:applyRestore`).
pub fn apply_backup_restore(
    existing: &[Section],
    imported: &[Section],
    replace: bool,
    now_ms: u64,
) -> Vec<Section> {
    if replace {
        let mut used_ids = HashSet::new();
        let mut out = Vec::with_capacity(imported.len());
        for (i, sec) in imported.iter().enumerate() {
            let mut s = sec.clone();
            if !is_valid_id(&s.id) || !used_ids.insert(s.id.clone()) {
                s.id = generate_uid("s", now_ms);
                used_ids.insert(s.id.clone());
            }
            s.sort_order = i;
            if let Some(items) = s.items.as_mut() {
                for it in items.iter_mut() {
                    if !is_valid_id(&it.id) || !used_ids.insert(it.id.clone()) {
                        it.id = generate_uid("i", now_ms);
                        used_ids.insert(it.id.clone());
                    }
                }
            }
            if let Some(groups) = s.groups.as_mut() {
                for g in groups.iter_mut() {
                    if !is_valid_id(&g.id) || !used_ids.insert(g.id.clone()) {
                        g.id = generate_uid("g", now_ms);
                        used_ids.insert(g.id.clone());
                    }
                    for it in g.items.iter_mut() {
                        if !is_valid_id(&it.id) || !used_ids.insert(it.id.clone()) {
                            it.id = generate_uid("i", now_ms);
                            used_ids.insert(it.id.clone());
                        }
                    }
                }
            }
            s.ensure_normalized(i);
            out.push(s);
        }
        return out;
    }

    // Merge mode: preserve existing, append imported with fresh IDs and unique names.
    let mut out = existing.to_vec();
    let mut used_names: HashSet<String> = existing.iter().map(|s| s.name.clone()).collect();
    let max_order = existing.iter().map(|s| s.sort_order).max().unwrap_or(0);
    let base_order = if existing.is_empty() { 0 } else { max_order + 1 };

    for (i, sec) in imported.iter().enumerate() {
        let mut cloned = clone_section_fresh(sec, now_ms);
        cloned.name = crate::trash::unique_section_name(&cloned.name, &mut used_names);
        cloned.sort_order = base_order + i;
        cloned.ensure_normalized(base_order + i);
        out.push(cloned);
    }
    out
}

/// Migrate legacy `courses` & `books` records into modern `Section` list.
pub fn migrate_legacy_records(courses: Option<&Value>, books: Option<&Value>, now_ms: u64) -> Vec<Section> {
    let mut out = Vec::new();
    if let Some(arr) = courses.and_then(|v| v.get("courses").or(Some(v))).and_then(Value::as_array) {
        for c in arr {
            let name = c.get("name").and_then(Value::as_str).unwrap_or("Bölüm").to_string();
            let topics = c.get("topics").and_then(Value::as_array).cloned().unwrap_or_default();
            let items: Vec<Item> = topics
                .into_iter()
                .map(|t| Item {
                    id: t.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| generate_uid("i", now_ms)),
                    title: t.get("title").and_then(Value::as_str).unwrap_or("Başlıksız").to_string(),
                    content: t.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
                    images: Vec::new(),
                    created_at: now_ms,
                    updated_at: now_ms,
                    extra: HashMap::new(),
                })
                .collect();
            out.push(Section {
                id: c.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| generate_uid("s", now_ms)),
                name,
                structure: SectionStructure::Flat,
                view_type: ViewType::List,
                icon: "📚".to_string(),
                color: "#ff6126".to_string(),
                sort_order: out.len(),
                items: Some(items),
                created_at: now_ms,
                updated_at: now_ms,
                ..Default::default()
            });
        }
    }
    if let Some(arr) = books.and_then(|v| v.get("books").or(Some(v))).and_then(Value::as_array) {
        for b in arr {
            let name = b.get("title").or_else(|| b.get("name")).and_then(Value::as_str).unwrap_or("Kitap").to_string();
            let chapters = b.get("chapters").and_then(Value::as_array).cloned().unwrap_or_default();
            let items: Vec<Item> = chapters
                .into_iter()
                .map(|ch| Item {
                    id: ch.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| generate_uid("i", now_ms)),
                    title: ch.get("title").and_then(Value::as_str).unwrap_or("Başlıksız").to_string(),
                    content: ch.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
                    images: Vec::new(),
                    created_at: now_ms,
                    updated_at: now_ms,
                    extra: HashMap::new(),
                })
                .collect();
            out.push(Section {
                id: b.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| generate_uid("s", now_ms)),
                name,
                structure: SectionStructure::Flat,
                view_type: ViewType::Grid,
                icon: "✍️".to_string(),
                color: "#4f9dff".to_string(),
                sort_order: out.len(),
                items: Some(items),
                created_at: now_ms,
                updated_at: now_ms,
                ..Default::default()
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_merge_deduplicates_names_and_regenerates_ids() {
        let existing = vec![Section {
            id: "s_1".into(),
            name: "Notlar".into(),
            items: Some(vec![Item {
                id: "i_1".into(),
                title: "A".into(),
                ..Default::default()
            }]),
            ..Default::default()
        }];
        let imported = vec![Section {
            id: "s_1".into(),
            name: "Notlar".into(),
            items: Some(vec![Item {
                id: "i_1".into(),
                title: "B".into(),
                ..Default::default()
            }]),
            ..Default::default()
        }];
        let merged = apply_backup_restore(&existing, &imported, false, 1700000000000);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[1].name, "Notlar (2)");
        assert_ne!(merged[1].id, "s_1");
        assert_ne!(merged[1].items.as_ref().unwrap()[0].id, "i_1");
    }

    #[test]
    fn lenient_deserialization_handles_nulls_and_floats() {
        let json_sections = r#"{
            "sections": [{
                "id": "s_1",
                "name": "Test",
                "structure": null,
                "type": "GRID",
                "icon": null,
                "color": null,
                "sortOrder": 1.0,
                "hidden": null,
                "items": [{
                    "id": "i_1",
                    "title": null,
                    "content": "<p>İçerik</p>",
                    "images": null,
                    "createdAt": 1700000000000.5,
                    "updatedAt": null
                }],
                "createdAt": 1700000000000.0,
                "updatedAt": 1700000000000
            }]
        }"#;
        let env: SectionsEnvelope = serde_json::from_str(json_sections).expect("sections parse");
        assert_eq!(env.sections.len(), 1);
        assert_eq!(env.sections[0].view_type, ViewType::Grid);
        assert_eq!(env.sections[0].sort_order, 1);

        let json_trash = r#"{
            "items": [{
                "id": "tr_1",
                "type": "item",
                "deletedAt": 1700000000000.0,
                "payload": {"id": "i_1", "title": "Not"},
                "sectionId": "s_1",
                "sectionName": null,
                "sectionIcon": null,
                "groupId": null,
                "groupName": null,
                "index": 0.0
            }]
        }"#;
        let tenv: TrashEnvelope = serde_json::from_str(json_trash).expect("trash parse");
        assert_eq!(tenv.items.len(), 1);
        assert_eq!(tenv.items[0].index, 0);
    }
}
