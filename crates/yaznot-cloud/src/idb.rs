//! Async IndexedDB wrapper (`yaznot` v1, store `kv`) with connection pooling,
//! `tx.oncomplete` write durability, leak-free callbacks, and account-namespaced keys.

use std::cell::RefCell;

use js_sys::Array;
use serde_json::Value;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, IdbDatabase, IdbObjectStore, IdbRequest, IdbTransaction, IdbTransactionMode};

use crate::js_err::CloudError;
use crate::sync::{CONFLICT_LOG_KEY, DIRTY_KEY, META_PREFIX};
use crate::vault::{KeyValueStorage, LAST_UID_KEY, LEGACY_OWNER_KEY};

pub const DB_NAME: &str = "yaznot";
pub const DB_VERSION: u32 = 1;
pub const LOCAL_STORE: &str = "kv";

struct CachedDb {
    db: IdbDatabase,
    _on_version_change: Closure<dyn FnMut(Event)>,
    _on_close: Closure<dyn FnMut(Event)>,
}

thread_local! {
    static CACHED_DB: RefCell<Option<CachedDb>> = const { RefCell::new(None) };
}

/// Account-namespaced IndexedDB key (`u/<uid>/<key>` or `u/anon/<key>`).
pub fn ns_key(uid: Option<&str>, key: &str) -> String {
    format!("u/{}/{key}", uid.unwrap_or("anon"))
}

fn clear_cached_db() {
    CACHED_DB.with(|slot| {
        if let Some(cached) = slot.borrow_mut().take() {
            cached.db.set_onversionchange(None);
            cached.db.set_onclose(None);
            cached.db.close();
        }
    });
}

/// Await an `IdbRequest` without leaking closures (both callbacks are unregistered and dropped on settle or cancel).
async fn await_idb_request(req: &IdbRequest) -> Result<JsValue, CloudError> {
    struct ReqCleanup<'a>(&'a IdbRequest);
    impl Drop for ReqCleanup<'_> {
        fn drop(&mut self) {
            self.0.set_onsuccess(None);
            self.0.set_onerror(None);
        }
    }

    let mut on_ok_slot: Option<Closure<dyn FnMut(Event)>> = None;
    let mut on_err_slot: Option<Closure<dyn FnMut(Event)>> = None;

    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        let req_ok = req.clone();
        let on_success = Closure::once(move |_: Event| {
            let res = req_ok.result().unwrap_or(JsValue::UNDEFINED);
            let _ = resolve.call1(&JsValue::NULL, &res);
        });
        req.set_onsuccess(Some(on_success.as_ref().unchecked_ref()));
        on_ok_slot = Some(on_success);

        let req_err = req.clone();
        let on_error = Closure::once(move |_: Event| {
            let err = js_sys::Reflect::get(&req_err, &JsValue::from_str("error"))
                .ok()
                .filter(|v| !v.is_null() && !v.is_undefined())
                .unwrap_or_else(|| JsValue::from_str("IndexedDB request error"));
            let _ = reject.call1(&JsValue::NULL, &err);
        });
        req.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_err_slot = Some(on_error);
    });

    let _cleanup = ReqCleanup(req);
    let res = wasm_bindgen_futures::JsFuture::from(promise).await;
    drop(_cleanup);
    drop(on_ok_slot);
    drop(on_err_slot);
    res.map_err(CloudError::from)
}

/// Await an `IdbTransaction` to commit (`oncomplete`) without leaking closures.
async fn await_idb_tx(tx: &IdbTransaction) -> Result<(), CloudError> {
    struct TxCleanup<'a>(&'a IdbTransaction);
    impl Drop for TxCleanup<'_> {
        fn drop(&mut self) {
            self.0.set_oncomplete(None);
            self.0.set_onerror(None);
            self.0.set_onabort(None);
        }
    }

    let mut on_complete_slot: Option<Closure<dyn FnMut(Event)>> = None;
    let mut on_err_slot: Option<Closure<dyn FnMut(Event)>> = None;
    let mut on_abort_slot: Option<Closure<dyn FnMut(Event)>> = None;

    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        let on_complete = Closure::once(move |_: Event| {
            let _ = resolve.call1(&JsValue::NULL, &JsValue::UNDEFINED);
        });
        tx.set_oncomplete(Some(on_complete.as_ref().unchecked_ref()));
        on_complete_slot = Some(on_complete);

        let tx_err = tx.clone();
        let reject_err = reject.clone();
        let on_error = Closure::once(move |_: Event| {
            let err = tx_err
                .error()
                .map(JsValue::from)
                .unwrap_or_else(|| JsValue::from_str("IndexedDB transaction error"));
            let _ = reject_err.call1(&JsValue::NULL, &err);
        });
        tx.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_err_slot = Some(on_error);

        let tx_ab = tx.clone();
        let on_abort = Closure::once(move |_: Event| {
            let err = tx_ab
                .error()
                .map(JsValue::from)
                .unwrap_or_else(|| JsValue::from_str("IndexedDB transaction aborted"));
            let _ = reject.call1(&JsValue::NULL, &err);
        });
        tx.set_onabort(Some(on_abort.as_ref().unchecked_ref()));
        on_abort_slot = Some(on_abort);
    });

    let _cleanup = TxCleanup(tx);
    let res = wasm_bindgen_futures::JsFuture::from(promise).await;
    drop(_cleanup);
    drop(on_complete_slot);
    drop(on_err_slot);
    drop(on_abort_slot);
    res.map(|_| ()).map_err(CloudError::from)
}

async fn open_db() -> Result<IdbDatabase, CloudError> {
    if let Some(db) = CACHED_DB.with(|slot| slot.borrow().as_ref().map(|c| c.db.clone())) {
        return Ok(db);
    }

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
            && !db.object_store_names().contains(LOCAL_STORE)
        {
            let _ = db.create_object_store(LOCAL_STORE);
        }
    });
    open_req.set_onupgradeneeded(Some(upgrade_cb.as_ref().unchecked_ref()));

    let idb_req: &IdbRequest = open_req.unchecked_ref();
    let db_val = await_idb_request(idb_req).await;
    open_req.set_onupgradeneeded(None);
    drop(upgrade_cb);

    let db: IdbDatabase = db_val?
        .dyn_into()
        .map_err(|e| CloudError::new(format!("failed to cast IdbDatabase: {e:?}")))?;

    // Defer clearing cache to a microtask so closures are never dropped while running.
    let on_vc = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        wasm_bindgen_futures::spawn_local(async {
            clear_cached_db();
        });
    });
    let on_close = Closure::<dyn FnMut(Event)>::new(move |_: Event| {
        wasm_bindgen_futures::spawn_local(async {
            clear_cached_db();
        });
    });
    db.set_onversionchange(Some(on_vc.as_ref().unchecked_ref()));
    db.set_onclose(Some(on_close.as_ref().unchecked_ref()));

    let db_ret = db.clone();
    CACHED_DB.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some(prev) = guard.replace(CachedDb {
            db,
            _on_version_change: on_vc,
            _on_close: on_close,
        }) {
            prev.db.set_onversionchange(None);
            prev.db.set_onclose(None);
            prev.db.close();
        }
    });
    Ok(db_ret)
}

async fn open_tx_and_store(
    mode: IdbTransactionMode,
) -> Result<(IdbTransaction, IdbObjectStore), CloudError> {
    let db = open_db().await?;
    match db.transaction_with_str_and_mode(LOCAL_STORE, mode) {
        Ok(tx) => {
            let store = tx.object_store(LOCAL_STORE)?;
            Ok((tx, store))
        }
        Err(_) => {
            // Cached connection may have closed unexpectedly (e.g. mobile browser backgrounding) — reopen once.
            clear_cached_db();
            let db = open_db().await?;
            let tx = db.transaction_with_str_and_mode(LOCAL_STORE, mode)?;
            let store = tx.object_store(LOCAL_STORE)?;
            Ok((tx, store))
        }
    }
}

/// Convert a `serde_json::Value` to a `JsValue` suitable for IndexedDB structured clone.
fn value_to_js(val: &Value) -> Result<JsValue, CloudError> {
    let json_str = serde_json::to_string(val)?;
    js_sys::JSON::parse(&json_str).map_err(CloudError::from)
}

/// Convert an IndexedDB `JsValue` into a JSON string without intermediate `serde_json::Value`.
fn js_to_json_str(val: &JsValue) -> Result<Option<String>, CloudError> {
    if val.is_null() || val.is_undefined() {
        return Ok(None);
    }
    let json_str = js_sys::JSON::stringify(val)?
        .as_string()
        .ok_or_else(|| CloudError::new("failed to stringify IndexedDB value"))?;
    Ok(Some(json_str))
}

/// Convert an IndexedDB `JsValue` back into `serde_json::Value`.
fn js_to_value(val: &JsValue) -> Result<Option<Value>, CloudError> {
    let Some(json_str) = js_to_json_str(val)? else {
        return Ok(None);
    };
    let parsed: Value = serde_json::from_str(&json_str)?;
    Ok(Some(parsed))
}

/// Zero-`serde_json::Value` read path returning a serialized JSON string directly.
pub async fn raw_get_json_str(storage_key: &str) -> Result<Option<String>, CloudError> {
    let (_tx, store) = open_tx_and_store(IdbTransactionMode::Readonly).await?;
    let req = store.get(&JsValue::from_str(storage_key))?;
    let res = await_idb_request(&req).await?;
    js_to_json_str(&res)
}

pub async fn raw_get(storage_key: &str) -> Result<Option<Value>, CloudError> {
    let (_tx, store) = open_tx_and_store(IdbTransactionMode::Readonly).await?;
    let req = store.get(&JsValue::from_str(storage_key))?;
    let res = await_idb_request(&req).await?;
    js_to_value(&res)
}

pub async fn raw_set(storage_key: &str, val: &Value) -> Result<(), CloudError> {
    let (tx, store) = open_tx_and_store(IdbTransactionMode::Readwrite).await?;
    let js_val = value_to_js(val)?;
    let _req = store.put_with_key(&js_val, &JsValue::from_str(storage_key))?;
    await_idb_tx(&tx).await
}

/// Zero-`serde_json::Value` write path directly from a serialized JSON string, committed via `tx.oncomplete`.
pub async fn raw_set_json_str(storage_key: &str, json_str: &str) -> Result<(), CloudError> {
    let (tx, store) = open_tx_and_store(IdbTransactionMode::Readwrite).await?;
    let js_val = js_sys::JSON::parse(json_str).map_err(CloudError::from)?;
    let _req = store.put_with_key(&js_val, &JsValue::from_str(storage_key))?;
    await_idb_tx(&tx).await
}

pub async fn raw_delete(storage_key: &str) -> Result<(), CloudError> {
    let (tx, store) = open_tx_and_store(IdbTransactionMode::Readwrite).await?;
    let _req = store.delete(&JsValue::from_str(storage_key))?;
    await_idb_tx(&tx).await
}

pub async fn raw_keys() -> Result<Vec<String>, CloudError> {
    let (_tx, store) = open_tx_and_store(IdbTransactionMode::Readonly).await?;
    let req = store.get_all_keys()?;
    let res = await_idb_request(&req).await?;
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
        if raw_get_json_str(&target).await.ok().flatten().is_none()
            && let Ok(Some(json_str)) = raw_get_json_str(&key).await
        {
            let _ = raw_set_json_str(&target, &json_str).await;
        }
    }

    let ls_keys = store.keys();
    let meta_ns_prefix = format!("{META_PREFIX}u/");
    for k in ls_keys {
        if k.starts_with(META_PREFIX) && !k.starts_with(&meta_ns_prefix) {
            let suffix = &k[META_PREFIX.len()..];
            let target_meta = format!("{META_PREFIX}u/{active_uid}/{suffix}");
            if store.get(&target_meta).is_none()
                && let Some(meta_val) = store.get(&k)
            {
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
