//! Strongly-typed YazNot data models, structural fingerprint, legacy migration, and backup restore.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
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
        s.trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite() && *f >= 0.0)
            .map(|f| f.round() as u64)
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
    Ok(value_to_u64(&v)
        .map(|n| n.clamp(14, 24) as u16)
        .unwrap_or(17))
}

fn de_line_height<'de, D>(de: D) -> Result<u16, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(de)?;
    Ok(value_to_u64(&v)
        .map(|n| n.clamp(140, 220) as u16)
        .unwrap_or(185))
}

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn generate_uid(prefix: &str, now_ms: u64) -> String {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    let mixed = now_ms
        .wrapping_mul(6364136223846793005)
        .wrapping_add(seq ^ 0x9E37_79B9_7F4A_7C15);
    format!(
        "{prefix}_{}_{}",
        radix36_u64(now_ms),
        radix36_u64(mixed & 0xFFFF_FFFF)
    )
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
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_opt_vec_or_null"
    )]
    pub items: Option<Vec<Item>>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_opt_vec_or_null"
    )]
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
        self.ensure_normalized_with_lang(index, crate::i18n::Lang::Tr);
    }

    pub fn ensure_normalized_with_lang(&mut self, index: usize, lang: crate::i18n::Lang) {
        let default_title = lang.pick("Başlıksız", "Untitled");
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
                        it.title = default_title.to_string();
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
                            it.title = default_title.to_string();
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

/// Strictly monotonic timestamp helper preventing backward clock-skew jumps.
pub fn bump_timestamp(prev: u64, now: u64) -> u64 {
    now.max(prev.saturating_add(1))
}

/// Structural fingerprint for background sync diffing.
pub fn sections_signature(sections: &[Section]) -> String {
    let mut buf = String::with_capacity(sections.len() * 128);
    for (si, s) in sections.iter().enumerate() {
        if si > 0 {
            buf.push('|');
        }
        let _ = write!(
            buf,
            "{}:{}:{}:{}:{:?}:{:?}:{}:{}:{}:(",
            s.id,
            s.name,
            s.icon,
            s.color,
            s.view_type,
            s.structure,
            s.hidden,
            s.sort_order,
            s.updated_at
        );
        match s.structure {
            SectionStructure::Flat => {
                if let Some(list) = s.items.as_ref() {
                    for (ii, it) in list.iter().enumerate() {
                        if ii > 0 {
                            buf.push(',');
                        }
                        let _ = write!(
                            buf,
                            "{}:{}:{}:{}",
                            it.id,
                            it.title,
                            quick_hash(&it.content),
                            it.updated_at
                        );
                    }
                }
            }
            SectionStructure::Grouped => {
                if let Some(gs) = s.groups.as_ref() {
                    for (gi, g) in gs.iter().enumerate() {
                        if gi > 0 {
                            buf.push(';');
                        }
                        let _ = write!(
                            buf,
                            "{}:{}:{}:{}:{}[",
                            g.id, g.name, g.icon, g.sort_order, g.updated_at
                        );
                        for (ii, it) in g.items.iter().enumerate() {
                            if ii > 0 {
                                buf.push(',');
                            }
                            let _ = write!(
                                buf,
                                "{}:{}:{}:{}",
                                it.id,
                                it.title,
                                quick_hash(&it.content),
                                it.updated_at
                            );
                        }
                        buf.push(']');
                    }
                }
            }
        }
        buf.push(')');
    }
    quick_hash(&buf)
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
    let base_order = if existing.is_empty() {
        0
    } else {
        max_order + 1
    };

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
pub fn migrate_legacy_records(
    courses: Option<&Value>,
    books: Option<&Value>,
    now_ms: u64,
) -> Vec<Section> {
    migrate_legacy_records_with_lang(courses, books, now_ms, crate::i18n::Lang::Tr)
}

/// Migrate legacy `courses` & `books` records with language-aware fallback titles.
pub fn migrate_legacy_records_with_lang(
    courses: Option<&Value>,
    books: Option<&Value>,
    now_ms: u64,
    lang: crate::i18n::Lang,
) -> Vec<Section> {
    let default_section = lang.pick("Bölüm", "Section");
    let default_book = lang.pick("Kitap", "Book");
    let default_title = lang.pick("Başlıksız", "Untitled");
    let mut out = Vec::new();
    if let Some(arr) = courses
        .and_then(|v| v.get("courses").or(Some(v)))
        .and_then(Value::as_array)
    {
        for c in arr {
            let name = c
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(default_section)
                .to_string();
            let topics = c
                .get("topics")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let items: Vec<Item> = topics
                .into_iter()
                .map(|t| Item {
                    id: t
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| generate_uid("i", now_ms)),
                    title: t
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(default_title)
                        .to_string(),
                    content: t
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    images: Vec::new(),
                    created_at: now_ms,
                    updated_at: now_ms,
                    extra: HashMap::new(),
                })
                .collect();
            out.push(Section {
                id: c
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| generate_uid("s", now_ms)),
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
    if let Some(arr) = books
        .and_then(|v| v.get("books").or(Some(v)))
        .and_then(Value::as_array)
    {
        for b in arr {
            let name = b
                .get("title")
                .or_else(|| b.get("name"))
                .and_then(Value::as_str)
                .unwrap_or(default_book)
                .to_string();
            let chapters = b
                .get("chapters")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let items: Vec<Item> = chapters
                .into_iter()
                .map(|ch| Item {
                    id: ch
                        .get("id")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                        .unwrap_or_else(|| generate_uid("i", now_ms)),
                    title: ch
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(default_title)
                        .to_string(),
                    content: ch
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    images: Vec::new(),
                    created_at: now_ms,
                    updated_at: now_ms,
                    extra: HashMap::new(),
                })
                .collect();
            out.push(Section {
                id: b
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| generate_uid("s", now_ms)),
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

fn ts_of(updated_at: u64, created_at: u64) -> u64 {
    updated_at.max(created_at)
}

fn is_tombstoned(
    trashed: &HashMap<String, u64>,
    id: &str,
    updated_at: u64,
    created_at: u64,
) -> bool {
    trashed
        .get(id)
        .is_some_and(|&deleted_at| deleted_at >= ts_of(updated_at, created_at))
}

fn trash_entry_target_id(entry: &TrashEntry) -> Option<&str> {
    if let Some(id) = entry
        .payload
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Some(id);
    }
    match entry.entry_type {
        TrashType::Section => entry
            .section_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| (!entry.id.is_empty()).then_some(entry.id.as_str())),
        TrashType::Group => entry
            .group_id
            .as_deref()
            .filter(|s| !s.is_empty())
            .or_else(|| (!entry.id.is_empty()).then_some(entry.id.as_str())),
        TrashType::Item => (!entry.id.is_empty()).then_some(entry.id.as_str()),
    }
}

type WinningItemLoc<'a> = (bool, u64, bool, &'a str, Option<&'a str>);

fn merge_items_lww<'a>(
    sec_id: &str,
    grp_id: Option<&str>,
    local_items: &[Item],
    cloud_items: &[Item],
    trashed_items: &HashMap<String, u64>,
    latest_item_by_id: &HashMap<&'a str, (u64, bool, &'a Item)>,
    winning_loc_by_id: &HashMap<&'a str, WinningItemLoc<'a>>,
) -> Vec<Item> {
    let mut seen: HashSet<&str> = HashSet::with_capacity(cloud_items.len() + local_items.len());
    let mut ordered_ids: Vec<&str> = Vec::with_capacity(cloud_items.len() + local_items.len());

    for it in cloud_items.iter().chain(local_items.iter()) {
        if seen.insert(it.id.as_str()) {
            ordered_ids.push(it.id.as_str());
        }
    }

    let mut out = Vec::new();
    for id in ordered_ids {
        let Some(&(_, _, _, win_sec, win_grp)) = winning_loc_by_id.get(id) else {
            continue;
        };
        if win_sec != sec_id || win_grp != grp_id {
            continue;
        }
        let Some(&(_, _, winning_item)) = latest_item_by_id.get(id) else {
            continue;
        };
        if is_tombstoned(
            trashed_items,
            &winning_item.id,
            winning_item.updated_at,
            winning_item.created_at,
        ) {
            continue;
        }
        out.push(winning_item.clone());
    }
    out
}

fn merge_groups_lww<'a>(
    sec_id: &str,
    local_groups: &[Group],
    cloud_groups: &[Group],
    trashed_groups: &HashMap<String, u64>,
    trashed_items: &HashMap<String, u64>,
    latest_item_by_id: &HashMap<&'a str, (u64, bool, &'a Item)>,
    winning_loc_by_id: &HashMap<&'a str, WinningItemLoc<'a>>,
) -> Vec<Group> {
    let local_map: HashMap<&str, &Group> =
        local_groups.iter().map(|g| (g.id.as_str(), g)).collect();
    let cloud_map: HashMap<&str, &Group> =
        cloud_groups.iter().map(|g| (g.id.as_str(), g)).collect();

    let mut seen_ids: HashSet<&str> =
        HashSet::with_capacity(cloud_groups.len() + local_groups.len());
    let mut ordered_ids: Vec<&str> = Vec::with_capacity(cloud_groups.len() + local_groups.len());
    for g in cloud_groups {
        if seen_ids.insert(g.id.as_str()) {
            ordered_ids.push(g.id.as_str());
        }
    }
    for g in local_groups {
        if seen_ids.insert(g.id.as_str()) {
            ordered_ids.push(g.id.as_str());
        }
    }

    let mut out = Vec::new();
    for gid in ordered_ids {
        let lg = local_map.get(gid).copied();
        let cg = cloud_map.get(gid).copied();
        let mut base = match (lg, cg) {
            (Some(l), Some(c)) => {
                if ts_of(l.updated_at, l.created_at) >= ts_of(c.updated_at, c.created_at) {
                    l.clone()
                } else {
                    c.clone()
                }
            }
            (Some(l), None) => l.clone(),
            (None, Some(c)) => c.clone(),
            (None, None) => continue,
        };
        if is_tombstoned(trashed_groups, &base.id, base.updated_at, base.created_at) {
            continue;
        }
        let l_items = lg.map(|g| g.items.as_slice()).unwrap_or(&[]);
        let c_items = cg.map(|g| g.items.as_slice()).unwrap_or(&[]);
        base.items = merge_items_lww(
            sec_id,
            Some(gid),
            l_items,
            c_items,
            trashed_items,
            latest_item_by_id,
            winning_loc_by_id,
        );
        out.push(base);
    }
    out.sort_by_key(|g| g.sort_order);
    out
}

/// Trash listelerini union-merge eder, duplicate (type, id) için en yeni deleted_at değerini korur
/// ve `max_age_ms` süresini aşan eski kayıtları budar.
pub fn merge_trash_lww(
    local: &[TrashEntry],
    cloud: &[TrashEntry],
    now_ms: u64,
    max_age_ms: u64,
) -> Vec<TrashEntry> {
    let type_tag = |t: TrashType| -> u8 {
        match t {
            TrashType::Section => 0,
            TrashType::Group => 1,
            TrashType::Item => 2,
        }
    };
    let mut map: HashMap<(u8, String), TrashEntry> = HashMap::new();
    for entry in cloud.iter().chain(local.iter()) {
        let key = (type_tag(entry.entry_type), entry.id.clone());
        match map.get_mut(&key) {
            Some(existing) => {
                if entry.deleted_at > existing.deleted_at {
                    *existing = entry.clone();
                }
            }
            None => {
                map.insert(key, entry.clone());
            }
        }
    }
    let mut out: Vec<TrashEntry> = map
        .into_values()
        .filter(|e| {
            if now_ms == 0 || max_age_ms == 0 || e.deleted_at == 0 {
                true
            } else {
                now_ms.saturating_sub(e.deleted_at) <= max_age_ms
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.deleted_at
            .cmp(&a.deleted_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    out
}

/// İki cihazdan gelen `Section` listelerini item/group/section bazında Last-Write-Wins (LWW)
/// stratejisiyle birleştirir; `trash` içindeki daha yeni silme kayıtlarına saygı duyar.
pub fn merge_sections_lww(
    local: &[Section],
    cloud: &[Section],
    trash: &[TrashEntry],
) -> Vec<Section> {
    let mut trashed_sections: HashMap<String, u64> = HashMap::new();
    let mut trashed_groups: HashMap<String, u64> = HashMap::new();
    let mut trashed_items: HashMap<String, u64> = HashMap::new();

    for entry in trash {
        let Some(target_id) = trash_entry_target_id(entry) else {
            continue;
        };
        let target = match entry.entry_type {
            TrashType::Section => &mut trashed_sections,
            TrashType::Group => &mut trashed_groups,
            TrashType::Item => &mut trashed_items,
        };
        target
            .entry(target_id.to_string())
            .and_modify(|ts| *ts = (*ts).max(entry.deleted_at))
            .or_insert(entry.deleted_at);
    }

    let local_map: HashMap<&str, &Section> = local.iter().map(|s| (s.id.as_str(), s)).collect();
    let cloud_map: HashMap<&str, &Section> = cloud.iter().map(|s| (s.id.as_str(), s)).collect();

    let mut seen_ids: HashSet<&str> = HashSet::with_capacity(cloud.len() + local.len());
    let mut ordered_ids: Vec<&str> = Vec::with_capacity(cloud.len() + local.len());
    for s in cloud {
        if seen_ids.insert(s.id.as_str()) {
            ordered_ids.push(s.id.as_str());
        }
    }
    for s in local {
        if seen_ids.insert(s.id.as_str()) {
            ordered_ids.push(s.id.as_str());
        }
    }

    // First determine surviving sections and their winning structure (local wins timestamp ties).
    let mut surviving_sections: Vec<(&str, Section)> = Vec::new();
    let mut winning_structure_by_sec: HashMap<&str, SectionStructure> = HashMap::new();
    for sid in ordered_ids {
        let ls = local_map.get(sid).copied();
        let cs = cloud_map.get(sid).copied();
        let base = match (ls, cs) {
            (Some(l), Some(c)) => {
                if ts_of(l.updated_at, l.created_at) >= ts_of(c.updated_at, c.created_at) {
                    l.clone()
                } else {
                    c.clone()
                }
            }
            (Some(l), None) => l.clone(),
            (None, Some(c)) => c.clone(),
            (None, None) => continue,
        };
        if is_tombstoned(
            &trashed_sections,
            &base.id,
            base.updated_at,
            base.created_at,
        ) {
            continue;
        }
        winning_structure_by_sec.insert(sid, base.structure);
        surviving_sections.push((sid, base));
    }

    // Build cross-container item winner & winning location maps to deduplicate moved/converted items.
    struct ItemWinnerAcc<'a> {
        trashed_items: &'a HashMap<String, u64>,
        winning_structure_by_sec: &'a HashMap<&'a str, SectionStructure>,
        latest_item_by_id: HashMap<&'a str, (u64, bool, &'a Item)>,
        winning_loc_by_id: HashMap<&'a str, WinningItemLoc<'a>>,
    }
    impl<'a> ItemWinnerAcc<'a> {
        fn record(
            &mut self,
            sec_id: &'a str,
            grp_id: Option<&'a str>,
            it: &'a Item,
            is_local: bool,
        ) {
            if is_tombstoned(self.trashed_items, &it.id, it.updated_at, it.created_at) {
                return;
            }
            let Some(&win_struct) = self.winning_structure_by_sec.get(sec_id) else {
                return;
            };
            let item_ts = ts_of(it.updated_at, it.created_at);
            let matches_struct = matches!(
                (win_struct, grp_id),
                (SectionStructure::Flat, None) | (SectionStructure::Grouped, Some(_))
            );
            self.latest_item_by_id
                .entry(it.id.as_str())
                .and_modify(|entry| {
                    if (item_ts, is_local) >= (entry.0, entry.1) {
                        *entry = (item_ts, is_local, it);
                    }
                })
                .or_insert((item_ts, is_local, it));
            self.winning_loc_by_id
                .entry(it.id.as_str())
                .and_modify(|entry| {
                    if (matches_struct, item_ts, is_local) >= (entry.0, entry.1, entry.2) {
                        *entry = (matches_struct, item_ts, is_local, sec_id, grp_id);
                    }
                })
                .or_insert((matches_struct, item_ts, is_local, sec_id, grp_id));
        }
    }

    let mut acc = ItemWinnerAcc {
        trashed_items: &trashed_items,
        winning_structure_by_sec: &winning_structure_by_sec,
        latest_item_by_id: HashMap::new(),
        winning_loc_by_id: HashMap::new(),
    };

    for (secs, is_local) in [(cloud, false), (local, true)] {
        for sec in secs {
            if !winning_structure_by_sec.contains_key(sec.id.as_str()) {
                continue;
            }
            if let Some(items) = sec.items.as_deref() {
                for it in items {
                    acc.record(sec.id.as_str(), None, it, is_local);
                }
            }
            if let Some(groups) = sec.groups.as_deref() {
                for g in groups {
                    if is_tombstoned(&trashed_groups, &g.id, g.updated_at, g.created_at) {
                        continue;
                    }
                    for it in &g.items {
                        acc.record(sec.id.as_str(), Some(g.id.as_str()), it, is_local);
                    }
                }
            }
        }
    }
    let ItemWinnerAcc {
        latest_item_by_id,
        winning_loc_by_id,
        ..
    } = acc;

    let mut out = Vec::with_capacity(surviving_sections.len());
    for (sid, mut base) in surviving_sections {
        let ls = local_map.get(sid).copied();
        let cs = cloud_map.get(sid).copied();

        match base.structure {
            SectionStructure::Flat => {
                let l_items = ls.and_then(|s| s.items.as_deref()).unwrap_or(&[]);
                let c_items = cs.and_then(|s| s.items.as_deref()).unwrap_or(&[]);
                base.items = Some(merge_items_lww(
                    sid,
                    None,
                    l_items,
                    c_items,
                    &trashed_items,
                    &latest_item_by_id,
                    &winning_loc_by_id,
                ));
            }
            SectionStructure::Grouped => {
                let l_groups = ls.and_then(|s| s.groups.as_deref()).unwrap_or(&[]);
                let c_groups = cs.and_then(|s| s.groups.as_deref()).unwrap_or(&[]);
                base.groups = Some(merge_groups_lww(
                    sid,
                    l_groups,
                    c_groups,
                    &trashed_groups,
                    &trashed_items,
                    &latest_item_by_id,
                    &winning_loc_by_id,
                ));
            }
        }
        out.push(base);
    }

    out.sort_by_key(|s| s.sort_order);
    for (idx, sec) in out.iter_mut().enumerate() {
        sec.ensure_normalized(idx);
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

    #[test]
    fn merge_sections_lww_preserves_newer_edits_from_both_devices_and_honors_trash() {
        let local = vec![Section {
            id: "sec1".into(),
            name: "Notlar".into(),
            structure: SectionStructure::Flat,
            sort_order: 0,
            updated_at: 100,
            items: Some(vec![
                Item {
                    id: "n_shared".into(),
                    title: "Eski PC".into(),
                    content: "pc eski".into(),
                    created_at: 10,
                    updated_at: 200,
                    ..Default::default()
                },
                Item {
                    id: "n_pc_only".into(),
                    title: "PC Yeni".into(),
                    content: "pc yeni icerik".into(),
                    created_at: 500,
                    updated_at: 500,
                    ..Default::default()
                },
                Item {
                    id: "n_deleted_on_phone".into(),
                    title: "Silinecek".into(),
                    content: "sil".into(),
                    created_at: 10,
                    updated_at: 150,
                    ..Default::default()
                },
            ]),
            ..Default::default()
        }];

        let cloud = vec![Section {
            id: "sec1".into(),
            name: "Notlar".into(),
            structure: SectionStructure::Flat,
            sort_order: 0,
            updated_at: 400,
            items: Some(vec![
                Item {
                    id: "n_shared".into(),
                    title: "Telefon Guncel".into(),
                    content: "gece telefondan yazildi".into(),
                    created_at: 10,
                    updated_at: 900,
                    ..Default::default()
                },
                Item {
                    id: "n_phone_only".into(),
                    title: "Telefon Yeni".into(),
                    content: "mobil not".into(),
                    created_at: 800,
                    updated_at: 800,
                    ..Default::default()
                },
            ]),
            ..Default::default()
        }];

        let trash = vec![TrashEntry {
            id: "n_deleted_on_phone".into(),
            entry_type: TrashType::Item,
            deleted_at: 600,
            payload: Value::Null,
            section_id: Some("sec1".into()),
            section_name: "Notlar".into(),
            section_icon: String::new(),
            group_id: None,
            group_name: String::new(),
            index: 0,
        }];

        let merged = merge_sections_lww(&local, &cloud, &trash);
        assert_eq!(merged.len(), 1);
        let items = merged[0].items.as_ref().expect("flat items");
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert!(ids.contains(&"n_shared"));
        assert!(ids.contains(&"n_pc_only"));
        assert!(ids.contains(&"n_phone_only"));
        assert!(!ids.contains(&"n_deleted_on_phone"));

        let shared = items.iter().find(|i| i.id == "n_shared").unwrap();
        assert_eq!(shared.title, "Telefon Guncel");
        assert_eq!(shared.content, "gece telefondan yazildi");
    }

    #[test]
    fn merge_trash_lww_unions_and_prunes() {
        let local = vec![
            TrashEntry {
                id: "a".into(),
                entry_type: TrashType::Item,
                deleted_at: 1_000,
                payload: Value::Null,
                section_id: None,
                section_name: String::new(),
                section_icon: String::new(),
                group_id: None,
                group_name: String::new(),
                index: 0,
            },
            TrashEntry {
                id: "old".into(),
                entry_type: TrashType::Item,
                deleted_at: 100,
                payload: Value::Null,
                section_id: None,
                section_name: String::new(),
                section_icon: String::new(),
                group_id: None,
                group_name: String::new(),
                index: 0,
            },
        ];
        let cloud = vec![
            TrashEntry {
                id: "a".into(),
                entry_type: TrashType::Item,
                deleted_at: 2_000,
                payload: Value::Null,
                section_id: None,
                section_name: String::new(),
                section_icon: String::new(),
                group_id: None,
                group_name: String::new(),
                index: 0,
            },
            TrashEntry {
                id: "b".into(),
                entry_type: TrashType::Group,
                deleted_at: 1_500,
                payload: Value::Null,
                section_id: None,
                section_name: String::new(),
                section_icon: String::new(),
                group_id: None,
                group_name: String::new(),
                index: 0,
            },
        ];
        let merged = merge_trash_lww(&local, &cloud, 2_500, 1_800);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].id, "a");
        assert_eq!(merged[0].deleted_at, 2_000);
        assert_eq!(merged[1].id, "b");
    }

    #[test]
    fn bump_timestamp_is_strictly_monotonic_under_clock_skew() {
        assert_eq!(bump_timestamp(1000, 2000), 2000);
        assert_eq!(bump_timestamp(2000, 2000), 2001);
        assert_eq!(bump_timestamp(5000, 2000), 5001);
        assert_eq!(bump_timestamp(u64::MAX, 1), u64::MAX);
    }

    #[test]
    fn sections_signature_tracks_group_rename_color_and_content() {
        let base = vec![Section {
            id: "s1".into(),
            name: "Notlar".into(),
            color: "#111111".into(),
            structure: SectionStructure::Grouped,
            groups: Some(vec![Group {
                id: "g1".into(),
                name: "Grup A".into(),
                icon: "📁".into(),
                sort_order: 0,
                updated_at: 10,
                items: vec![Item {
                    id: "i1".into(),
                    title: "Başlık".into(),
                    content: "<p>merhaba</p>".into(),
                    updated_at: 10,
                    ..Default::default()
                }],
                ..Default::default()
            }]),
            ..Default::default()
        }];
        let sig_base = sections_signature(&base);

        let mut color_changed = base.clone();
        color_changed[0].color = "#222222".into();
        assert_ne!(sections_signature(&color_changed), sig_base);

        let mut group_renamed = base.clone();
        group_renamed[0].groups.as_mut().unwrap()[0].name = "Grup B".into();
        assert_ne!(sections_signature(&group_renamed), sig_base);

        let mut content_changed = base.clone();
        content_changed[0].groups.as_mut().unwrap()[0].items[0].content = "<p>dunya</p>".into();
        assert_ne!(sections_signature(&content_changed), sig_base);
    }

    #[test]
    fn merge_sections_lww_honors_real_trash_payload_ids_and_restore_beats_tombstone() {
        let local = vec![Section {
            id: "s1".into(),
            name: "Notlar".into(),
            structure: SectionStructure::Flat,
            items: Some(vec![
                Item {
                    id: "i_deleted".into(),
                    title: "Silinen".into(),
                    updated_at: 100,
                    ..Default::default()
                },
                Item {
                    id: "i_restored".into(),
                    title: "Geri Yuklenen".into(),
                    updated_at: 700,
                    ..Default::default()
                },
            ]),
            ..Default::default()
        }];
        let cloud = vec![Section {
            id: "s1".into(),
            name: "Notlar".into(),
            structure: SectionStructure::Flat,
            items: Some(vec![Item {
                id: "i_deleted".into(),
                title: "Silinen".into(),
                updated_at: 100,
                ..Default::default()
            }]),
            ..Default::default()
        }];
        let trash = vec![
            TrashEntry {
                id: "tr_1".into(),
                entry_type: TrashType::Item,
                deleted_at: 500,
                payload: serde_json::json!({ "id": "i_deleted", "title": "Silinen" }),
                section_id: Some("s1".into()),
                section_name: "Notlar".into(),
                section_icon: String::new(),
                group_id: None,
                group_name: String::new(),
                index: 0,
            },
            TrashEntry {
                id: "tr_2".into(),
                entry_type: TrashType::Item,
                deleted_at: 500,
                payload: serde_json::json!({ "id": "i_restored", "title": "Geri Yuklenen" }),
                section_id: Some("s1".into()),
                section_name: "Notlar".into(),
                section_icon: String::new(),
                group_id: None,
                group_name: String::new(),
                index: 1,
            },
        ];

        let merged = merge_sections_lww(&local, &cloud, &trash);
        let items = merged[0].items.as_ref().unwrap();
        let ids: Vec<&str> = items.iter().map(|i| i.id.as_str()).collect();
        assert!(!ids.contains(&"i_deleted"));
        assert!(ids.contains(&"i_restored"));
    }

    #[test]
    fn merge_sections_lww_local_wins_timestamp_ties() {
        let local = vec![Section {
            id: "s1".into(),
            name: "Yerel Bolum".into(),
            structure: SectionStructure::Flat,
            updated_at: 1000,
            items: Some(vec![Item {
                id: "i1".into(),
                title: "Yeni Yerel Baslik".into(),
                content: "<p>yerel</p>".into(),
                updated_at: 2000,
                ..Default::default()
            }]),
            ..Default::default()
        }];
        let cloud = vec![Section {
            id: "s1".into(),
            name: "Bulut Bolum".into(),
            structure: SectionStructure::Flat,
            updated_at: 1000,
            items: Some(vec![Item {
                id: "i1".into(),
                title: "Eski Bulut Baslik".into(),
                content: "<p>bulut</p>".into(),
                updated_at: 2000,
                ..Default::default()
            }]),
            ..Default::default()
        }];
        let merged = merge_sections_lww(&local, &cloud, &[]);
        assert_eq!(merged[0].name, "Yerel Bolum");
        let item = &merged[0].items.as_ref().unwrap()[0];
        assert_eq!(item.title, "Yeni Yerel Baslik");
        assert_eq!(item.content, "<p>yerel</p>");
    }

    #[test]
    fn merge_sections_lww_deduplicates_moved_items_and_structure_changes() {
        let local = vec![
            Section {
                id: "s1".into(),
                name: "S1".into(),
                structure: SectionStructure::Grouped,
                updated_at: 300,
                groups: Some(vec![Group {
                    id: "g1".into(),
                    name: "Genel".into(),
                    sort_order: 0,
                    updated_at: 300,
                    items: vec![Item {
                        id: "i_moved".into(),
                        title: "Tasindi".into(),
                        updated_at: 400,
                        ..Default::default()
                    }],
                    ..Default::default()
                }]),
                ..Default::default()
            },
            Section {
                id: "s2".into(),
                name: "S2".into(),
                structure: SectionStructure::Flat,
                updated_at: 100,
                items: Some(vec![]),
                ..Default::default()
            },
        ];
        let cloud = vec![
            Section {
                id: "s1".into(),
                name: "S1".into(),
                structure: SectionStructure::Flat,
                updated_at: 100,
                items: Some(vec![Item {
                    id: "i_moved".into(),
                    title: "Eski Yer".into(),
                    updated_at: 100,
                    ..Default::default()
                }]),
                ..Default::default()
            },
            Section {
                id: "s2".into(),
                name: "S2".into(),
                structure: SectionStructure::Flat,
                updated_at: 100,
                items: Some(vec![Item {
                    id: "i_moved".into(),
                    title: "Eski S2".into(),
                    updated_at: 200,
                    ..Default::default()
                }]),
                ..Default::default()
            },
        ];

        let merged = merge_sections_lww(&local, &cloud, &[]);
        let s1 = merged.iter().find(|s| s.id == "s1").unwrap();
        let s2 = merged.iter().find(|s| s.id == "s2").unwrap();
        assert_eq!(s1.structure, SectionStructure::Grouped);
        assert_eq!(s1.groups.as_ref().unwrap()[0].items.len(), 1);
        assert_eq!(s1.groups.as_ref().unwrap()[0].items[0].title, "Tasindi");
        assert!(s2.items.as_ref().unwrap().is_empty());
    }
}
