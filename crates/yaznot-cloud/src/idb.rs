//! Async IndexedDB wrapper (`yaznot` v1, store `kv`) with account-namespaced keys.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::Array;
use serde_json::Value;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, IdbDatabase, IdbObjectStore, IdbRequest, IdbTransactionMode};

use crate::js_err::CloudError;
use crate::sync::{CONFLICT_LOG_KEY, DIRTY_KEY, META_PREFIX};
use crate::vault::{KeyValueStorage, LAST_UID_KEY, LEGACY_OWNER_KEY};

pub const DB_NAME: &str = "yaznot";
pub const DB_VERSION: u32 = 1;
pub const LOCAL_STORE: &str = "kv";

/// Account-namespaced IndexedDB key (`u/<uid>/<key>` or `u/anon/<key>`).
pub fn ns_key(uid: Option<&str>, key: &str) -> String {
    format!("u/{}/{key}", uid.unwrap_or("anon"))
}

fn await_idb_request(req: &IdbRequest) -> js_sys::Promise {
    let req_clone = req.clone();
    js_sys::Promise::new(&mut |resolve, reject| {
        let resolve_ok = resolve.clone();
        let req_ok = req_clone.clone();
        let on_success = Closure::once(move |_: Event| {
            let res = req_ok.result().unwrap_or(JsValue::UNDEFINED);
            let _ = resolve_ok.call1(&JsValue::NULL, &res);
        });
        req_clone.set_onsuccess(Some(on_success.as_ref().unchecked_ref()));
        on_success.forget();

        let reject_err = reject.clone();
        let req_err = req_clone.clone();
        let on_error = Closure::once(move |_: Event| {
            let err = js_sys::Reflect::get(&req_err, &JsValue::from_str("error"))
                .ok()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .unwrap_or_else(|| JsValue::from_str("IndexedDB request error"));
            let _ = reject_err.call1(&JsValue::NULL, &err);
        });
        req_clone.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_error.forget();
    })
}

async fn open_db() -> Result<IdbDatabase, CloudError> {
    let window = web_sys::window().ok_or_else(|| CloudError::new("window not available"))?;
    let factory = window
        .indexed_db()?
        .ok_or_else(|| CloudError::new("indexedDB not available"))?;
    let open_req = factory.open_with_u32(DB_NAME, DB_VERSION)?;

    let upgrade_cb = Closure::once(move |event: Event| {
        if let Some(target) = event.target()
            && let Ok(req) = target.dyn_into::<IdbRequest>()
                && let Ok(db_val) = req.result()
                    && let Ok(db) = db_val.dyn_into::<IdbDatabase>()
                        && !db.object_store_names().contains(LOCAL_STORE) {
                            let _ = db.create_object_store(LOCAL_STORE);
                        }
    });
    open_req.set_onupgradeneeded(Some(upgrade_cb.as_ref().unchecked_ref()));
    upgrade_cb.forget();

    let idb_req: &IdbRequest = open_req.unchecked_ref();
    let db_val = wasm_bindgen_futures::JsFuture::from(await_idb_request(idb_req)).await?;
    let db: IdbDatabase = db_val
        .dyn_into()
        .map_err(|e| CloudError::new(format!("failed to cast IdbDatabase: {e:?}")))?;
    Ok(db)
}

fn open_store(db: &IdbDatabase, mode: IdbTransactionMode) -> Result<IdbObjectStore, CloudError> {
    let tx = db.transaction_with_str_and_mode(LOCAL_STORE, mode)?;
    let store = tx.object_store(LOCAL_STORE)?;
    Ok(store)
}

/// Convert a `serde_json::Value` to a `JsValue` suitable for IndexedDB structured clone.
fn value_to_js(val: &Value) -> Result<JsValue, CloudError> {
    let json_str = serde_json::to_string(val)?;
    js_sys::JSON::parse(&json_str).map_err(CloudError::from)
}

/// Convert an IndexedDB `JsValue` back into `serde_json::Value`.
fn js_to_value(val: &JsValue) -> Result<Option<Value>, CloudError> {
    if val.is_null() || val.is_undefined() {
        return Ok(None);
    }
    let json_str = js_sys::JSON::stringify(val)?
        .as_string()
        .ok_or_else(|| CloudError::new("failed to stringify IndexedDB value"))?;
    let parsed: Value = serde_json::from_str(&json_str)?;
    Ok(Some(parsed))
}

pub async fn raw_get(storage_key: &str) -> Result<Option<Value>, CloudError> {
    let db = open_db().await?;
    let store = open_store(&db, IdbTransactionMode::Readonly)?;
    let req = store.get(&JsValue::from_str(storage_key))?;
    let res = wasm_bindgen_futures::JsFuture::from(await_idb_request(&req)).await?;
    db.close();
    js_to_value(&res)
}

pub async fn raw_set(storage_key: &str, val: &Value) -> Result<(), CloudError> {
    let db = open_db().await?;
    let store = open_store(&db, IdbTransactionMode::Readwrite)?;
    let js_val = value_to_js(val)?;
    let req = store.put_with_key(&js_val, &JsValue::from_str(storage_key))?;
    wasm_bindgen_futures::JsFuture::from(await_idb_request(&req)).await?;
    db.close();
    Ok(())
}

/// Zero-`serde_json::Value` write path directly from a serialized JSON string.
pub async fn raw_set_json_str(storage_key: &str, json_str: &str) -> Result<(), CloudError> {
    let db = open_db().await?;
    let store = open_store(&db, IdbTransactionMode::Readwrite)?;
    let js_val = js_sys::JSON::parse(json_str).map_err(CloudError::from)?;
    let req = store.put_with_key(&js_val, &JsValue::from_str(storage_key))?;
    wasm_bindgen_futures::JsFuture::from(await_idb_request(&req)).await?;
    db.close();
    Ok(())
}

pub async fn raw_delete(storage_key: &str) -> Result<(), CloudError> {
    let db = open_db().await?;
    let store = open_store(&db, IdbTransactionMode::Readwrite)?;
    let req = store.delete(&JsValue::from_str(storage_key))?;
    wasm_bindgen_futures::JsFuture::from(await_idb_request(&req)).await?;
    db.close();
    Ok(())
}

pub async fn raw_keys() -> Result<Vec<String>, CloudError> {
    let db = open_db().await?;
    let store = open_store(&db, IdbTransactionMode::Readonly)?;
    let req = store.get_all_keys()?;
    let res = wasm_bindgen_futures::JsFuture::from(await_idb_request(&req)).await?;
    db.close();
    let arr: Array = res
        .dyn_into()
        .map_err(|e| CloudError::new(format!("getAllKeys did not return Array: {e:?}")))?;
    let mut out = Vec::with_capacity(arr.length() as usize);
    for i in 0..arr.length() {
        if let Some(s) = arr.get(i).as_string() {
            out.push(s);
        }
    }
    Ok(out)
}

/// Migrate un-namespaced legacy local IndexedDB & `localStorage` entries into `u/<uid>/...`.
pub async fn migrate_legacy_local_data(
    store: &dyn KeyValueStorage,
    active_uid: &str,
) -> Result<(), CloudError> {
    if active_uid.is_empty() {
        return Ok(());
    }
    let marker = format!("yaznot_legacy_migrated:{active_uid}");
    if store.get(&marker).is_some() {
        return Ok(());
    }
    let last_uid_at_start = store.get(LAST_UID_KEY);

    let all_keys = raw_keys().await.unwrap_or_default();
    let legacy: Vec<String> = all_keys
        .into_iter()
        .filter(|k| !k.starts_with("u/"))
        .collect();

    if legacy.is_empty() {
        store.set(&marker, "1");
        return Ok(());
    }

    let owner = match store.get(LEGACY_OWNER_KEY) {
        Some(existing) if !existing.is_empty() => existing,
        _ => {
            let chosen = last_uid_at_start.unwrap_or_else(|| active_uid.to_string());
            store.set(LEGACY_OWNER_KEY, &chosen);
            chosen
        }
    };

    if owner != active_uid {
        store.set(&marker, "1");
        return Ok(());
    }

    for key in legacy {
        let target = format!("u/{active_uid}/{key}");
        if raw_get(&target).await.ok().flatten().is_none()
            && let Ok(Some(val)) = raw_get(&key).await {
                let _ = raw_set(&target, &val).await;
            }
    }

    let ls_keys = store.keys();
    let meta_ns_prefix = format!("{META_PREFIX}u/");
    for k in ls_keys {
        if k.starts_with(META_PREFIX) && !k.starts_with(&meta_ns_prefix) {
            let suffix = &k[META_PREFIX.len()..];
            let target_meta = format!("{META_PREFIX}u/{active_uid}/{suffix}");
            if store.get(&target_meta).is_none()
                && let Some(meta_val) = store.get(&k) {
                    store.set(&target_meta, &meta_val);
                }
        }
    }

    if let Some(old_dirty) = store.get(DIRTY_KEY) {
        let target_dirty = format!("{DIRTY_KEY}:{active_uid}");
        if store.get(&target_dirty).is_none() {
            store.set(&target_dirty, &old_dirty);
        }
    }
    if let Some(old_conflicts) = store.get(CONFLICT_LOG_KEY) {
        let target_conflicts = format!("{CONFLICT_LOG_KEY}:{active_uid}");
        if store.get(&target_conflicts).is_none() {
            store.set(&target_conflicts, &old_conflicts);
        }
    }

    store.set(&marker, "1");
    Ok(())
}

/// Clear all IndexedDB keys and sync metadata for the given account (`u/<uid>/...`).
pub async fn clear_account_cache(
    store: &dyn KeyValueStorage,
    active_uid: Option<&str>,
) -> Result<(), CloudError> {
    let prefix = format!("u/{}/", active_uid.unwrap_or("anon"));
    let keys = raw_keys().await?;
    for key in keys {
        if key.starts_with(&prefix) {
            let _ = raw_delete(&key).await;
        }
    }

    let meta_prefix = format!("{META_PREFIX}{prefix}");
    for k in store.keys() {
        if k.starts_with(&meta_prefix) {
            store.remove(&k);
        }
    }
    let uid_label = active_uid.unwrap_or("anon");
    store.remove(&format!("{DIRTY_KEY}:{uid_label}"));
    store.remove(&format!("{CONFLICT_LOG_KEY}:{uid_label}"));
    Ok(())
}

// Keep unused Rc/RefCell import clean if not needed
#[allow(dead_code)]
fn _phantom_keep(_: Rc<RefCell<()>>) {}
