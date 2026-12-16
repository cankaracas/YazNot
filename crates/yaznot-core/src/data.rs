//! Notebook data schema normalization matching `ui/app.js:normalizeSectionsList`.

use serde_json::{Map, Value};

fn normalize_items_array(val: &mut Value) {
    if !val.is_array() {
        *val = Value::Array(Vec::new());
    }
    if let Some(items) = val.as_array_mut() {
        for item in items.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                if !obj.get("title").is_some_and(Value::is_string) {
                    obj.insert("title".to_string(), Value::String("Başlıksız".to_string()));
                }
                if !obj.get("content").is_some_and(Value::is_string) {
                    obj.insert("content".to_string(), Value::String(String::new()));
                }
            }
        }
    }
}

/// Normalize a JSON array of sections in-place, preserving unknown fields and key order.
pub fn normalize_sections_value(sections: &mut Value) {
    let Some(arr) = sections.as_array_mut() else {
        return;
    };
    for (i, sec) in arr.iter_mut().enumerate() {
        let Some(obj) = sec.as_object_mut() else {
            continue;
        };
        if !obj.get("sortOrder").is_some_and(Value::is_number) {
            obj.insert("sortOrder".to_string(), Value::from(i as u64));
        }
        if !obj.get("type").is_some_and(Value::is_string) {
            obj.insert("type".to_string(), Value::String("list".to_string()));
        }
        let valid_icon = obj
            .get("icon")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        if !valid_icon {
            obj.insert("icon".to_string(), Value::String("📁".to_string()));
        }
        let has_structure = obj
            .get("structure")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        if !has_structure {
            obj.insert("structure".to_string(), Value::String("flat".to_string()));
        }

        let is_grouped = obj
            .get("structure")
            .and_then(Value::as_str)
            .is_some_and(|s| s == "grouped");

        if is_grouped {
            let groups = obj
                .entry("groups")
                .or_insert_with(|| Value::Array(Vec::new()));
            if !groups.is_array() {
                *groups = Value::Array(Vec::new());
            }
            if let Some(g_arr) = groups.as_array_mut() {
                for (gi, g) in g_arr.iter_mut().enumerate() {
                    if let Some(g_obj) = g.as_object_mut() {
                        normalize_group(g_obj, gi);
                    }
                }
            }
        } else {
            let items = obj
                .entry("items")
                .or_insert_with(|| Value::Array(Vec::new()));
            normalize_items_array(items);
        }
    }
}

fn normalize_group(g_obj: &mut Map<String, Value>, gi: usize) {
    if !g_obj.get("sortOrder").is_some_and(Value::is_number) {
        g_obj.insert("sortOrder".to_string(), Value::from(gi as u64));
    }
    let items = g_obj
        .entry("items")
        .or_insert_with(|| Value::Array(Vec::new()));
    normalize_items_array(items);
}

pub fn normalize_sections_json(json_str: &str) -> Result<String, String> {
    let mut val: Value =
        serde_json::from_str(json_str).map_err(|err| format!("Error: invalid JSON: {err}"))?;
    normalize_sections_value(&mut val);
    serde_json::to_string(&val).map_err(|err| format!("Error: serialize JSON: {err}"))
}
