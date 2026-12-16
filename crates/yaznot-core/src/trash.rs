//! Pure-Rust 30-day trash retention pruner and backup merge helpers.

use std::collections::HashSet;

use serde_json::{Map, Value};

/// Remove trash entries older than `cutoff_ms` (`now_ms - retention_ms`).
pub fn prune_expired_trash_json(trash_json: &str, cutoff_ms: u64) -> Result<String, String> {
    let val: Value = serde_json::from_str(trash_json).map_err(|e| format!("Error: {e}"))?;
    let Some(arr) = val.as_array() else {
        return Ok("[]".to_string());
    };
    let kept: Vec<Value> = arr
        .iter()
        .filter(|entry| entry.get("deletedAt").and_then(Value::as_u64).unwrap_or(0) >= cutoff_ms)
        .cloned()
        .collect();
    serde_json::to_string(&kept).map_err(|e| format!("Error: {e}"))
}

/// Deduplicate a section name against `used_names` using `"Name (2)"`, `"Name (3)"`, ...
pub fn unique_section_name(base: &str, used_names: &mut HashSet<String>) -> String {
    unique_section_name_with_lang(base, used_names, crate::i18n::Lang::Tr)
}

/// Language-aware section name deduplication.
pub fn unique_section_name_with_lang(
    base: &str,
    used_names: &mut HashSet<String>,
    lang: crate::i18n::Lang,
) -> String {
    let clean = if base.trim().is_empty() {
        lang.pick("Bölüm", "Section")
    } else {
        base.trim()
    };
    if !used_names.contains(clean) {
        used_names.insert(clean.to_string());
        return clean.to_string();
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{clean} ({n})");
        if !used_names.contains(&candidate) {
            used_names.insert(candidate.clone());
            return candidate;
        }
        n += 1;
    }
}

/// Collect all IDs from sections array and return non-colliding merged sections JSON.
pub fn merge_sections_json(existing_json: &str, imported_json: &str) -> Result<String, String> {
    let mut existing: Vec<Value> =
        serde_json::from_str(existing_json).map_err(|e| format!("Error: {e}"))?;
    let mut imported: Vec<Value> =
        serde_json::from_str(imported_json).map_err(|e| format!("Error: {e}"))?;

    let mut used_ids: HashSet<String> = HashSet::new();
    let mut used_names: HashSet<String> = HashSet::new();
    for s in &existing {
        if let Some(id) = s.get("id").and_then(Value::as_str) {
            used_ids.insert(id.to_string());
        }
        if let Some(name) = s.get("name").and_then(Value::as_str) {
            used_names.insert(name.to_string());
        }
        if let Some(items) = s.get("items").and_then(Value::as_array) {
            for it in items {
                if let Some(id) = it.get("id").and_then(Value::as_str) {
                    used_ids.insert(id.to_string());
                }
            }
        }
        if let Some(groups) = s.get("groups").and_then(Value::as_array) {
            for g in groups {
                if let Some(id) = g.get("id").and_then(Value::as_str) {
                    used_ids.insert(id.to_string());
                }
                if let Some(items) = g.get("items").and_then(Value::as_array) {
                    for it in items {
                        if let Some(id) = it.get("id").and_then(Value::as_str) {
                            used_ids.insert(id.to_string());
                        }
                    }
                }
            }
        }
    }

    let mut seq = 1usize;
    let mut next_id = |prefix: &str, current: Option<&str>| -> String {
        if let Some(c) = current
            && !c.is_empty()
            && !used_ids.contains(c)
        {
            used_ids.insert(c.to_string());
            return c.to_string();
        }
        loop {
            let cand = format!("{prefix}_imp_{seq}");
            seq += 1;
            if !used_ids.contains(&cand) {
                used_ids.insert(cand.clone());
                return cand;
            }
        }
    };

    for sec in &mut imported {
        if let Some(obj) = sec.as_object_mut() {
            let cur_id = obj.get("id").and_then(Value::as_str).map(str::to_string);
            let new_id = next_id("s", cur_id.as_deref());
            obj.insert("id".to_string(), Value::String(new_id));

            let cur_name = obj.get("name").and_then(Value::as_str).unwrap_or("Bölüm");
            let uniq_name = unique_section_name(cur_name, &mut used_names);
            obj.insert("name".to_string(), Value::String(uniq_name));

            remap_container_ids(obj, &mut next_id);
        }
    }

    existing.extend(imported);
    serde_json::to_string(&existing).map_err(|e| format!("Error: {e}"))
}

fn remap_container_ids(
    obj: &mut Map<String, Value>,
    next_id: &mut impl FnMut(&str, Option<&str>) -> String,
) {
    if let Some(items) = obj.get_mut("items").and_then(Value::as_array_mut) {
        for it in items {
            if let Some(it_obj) = it.as_object_mut() {
                let cur = it_obj.get("id").and_then(Value::as_str).map(str::to_string);
                it_obj.insert(
                    "id".to_string(),
                    Value::String(next_id("i", cur.as_deref())),
                );
            }
        }
    }
    if let Some(groups) = obj.get_mut("groups").and_then(Value::as_array_mut) {
        for g in groups {
            if let Some(g_obj) = g.as_object_mut() {
                let cur_g = g_obj.get("id").and_then(Value::as_str).map(str::to_string);
                g_obj.insert(
                    "id".to_string(),
                    Value::String(next_id("g", cur_g.as_deref())),
                );
                if let Some(items) = g_obj.get_mut("items").and_then(Value::as_array_mut) {
                    for it in items {
                        if let Some(it_obj) = it.as_object_mut() {
                            let cur = it_obj.get("id").and_then(Value::as_str).map(str::to_string);
                            it_obj.insert(
                                "id".to_string(),
                                Value::String(next_id("i", cur.as_deref())),
                            );
                        }
                    }
                }
            }
        }
    }
}
