//! Offline-first sync engine matching `ui/cloud-api.js` semantics.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use yaznot_core::text::quick_hash;

use crate::config::AppConfig;
use yaznot_core::models::{
    SectionsEnvelope, TrashEnvelope, merge_sections_lww, merge_trash_lww, sections_signature,
};

use crate::idb::{ns_key, raw_get, raw_set};
use crate::js_err::{CloudError, now_ms, parse_iso_ms, unix_ms_to_iso};
use crate::native_bridge;
use crate::rest::{kv_get, kv_upsert};
use crate::vault::KeyValueStorage;

pub const META_PREFIX: &str = "yaznot_meta_";
pub const DIRTY_KEY: &str = "yaznot_dirty_keys";
pub const CONFLICT_LOG_KEY: &str = "yaznot_conflicts";
pub const MAX_CONFLICT_LOG: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncMeta {
    pub local_updated_at: u64,
    pub cloud_updated_at: u64,
    pub cloud_sig: String,
    pub cloud_updated_at_raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConflictEntry {
    pub key: String,
    pub direction: String,
    pub detail: String,
    pub at: u64,
}

#[derive(Debug, Clone)]
pub struct SyncFromCloudResult {
    pub ok: bool,
    pub changed: bool,
    pub value: Option<Value>,
    pub needs_push: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullAction {
    KeepLocalDirty,
    NoChange,
    MergeDirtyWithCloud,
    ApplyCloud,
    PreserveLocalOverStaleCloud,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveResult {
    pub ok: bool,
    pub synced: bool,
    pub skipped: bool,
    pub pending: bool,
    pub no_user: bool,
}

pub fn meta_storage_key(uid: Option<&str>, key: &str) -> String {
    format!("{META_PREFIX}{}", ns_key(uid, key))
}

pub fn get_meta(store: &dyn KeyValueStorage, uid: Option<&str>, key: &str) -> SyncMeta {
    store
        .get(&meta_storage_key(uid, key))
        .and_then(|raw| serde_json::from_str::<SyncMeta>(&raw).ok())
        .unwrap_or_default()
}

pub fn set_meta(store: &dyn KeyValueStorage, uid: Option<&str>, key: &str, meta: &SyncMeta) {
    if let Ok(json) = serde_json::to_string(meta) {
        store.set(&meta_storage_key(uid, key), &json);
    }
}

pub fn dirty_storage_key(uid: Option<&str>) -> String {
    format!("{DIRTY_KEY}:{}", uid.unwrap_or("anon"))
}

pub fn get_dirty_keys(store: &dyn KeyValueStorage, uid: Option<&str>) -> Vec<String> {
    store
        .get(&dirty_storage_key(uid))
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

fn set_dirty_keys(store: &dyn KeyValueStorage, uid: Option<&str>, keys: &[String]) {
    if let Ok(json) = serde_json::to_string(keys) {
        store.set(&dirty_storage_key(uid), &json);
    }
}

pub fn mark_dirty(store: &dyn KeyValueStorage, uid: Option<&str>, key: &str) {
    let mut keys = get_dirty_keys(store, uid);
    if !keys.iter().any(|k| k == key) {
        keys.push(key.to_string());
        set_dirty_keys(store, uid, &keys);
    }
}

pub fn mark_clean(store: &dyn KeyValueStorage, uid: Option<&str>, key: &str) {
    let mut keys = get_dirty_keys(store, uid);
    let before = keys.len();
    keys.retain(|k| k != key);
    if keys.len() != before {
        set_dirty_keys(store, uid, &keys);
    }
}

pub fn is_dirty(store: &dyn KeyValueStorage, uid: Option<&str>, key: &str) -> bool {
    get_dirty_keys(store, uid).iter().any(|k| k == key)
}

pub fn conflict_storage_key(uid: Option<&str>) -> String {
    format!("{CONFLICT_LOG_KEY}:{}", uid.unwrap_or("anon"))
}

pub fn get_conflict_log(store: &dyn KeyValueStorage, uid: Option<&str>) -> Vec<ConflictEntry> {
    store
        .get(&conflict_storage_key(uid))
        .and_then(|raw| serde_json::from_str::<Vec<ConflictEntry>>(&raw).ok())
        .unwrap_or_default()
}

pub fn log_conflict(
    store: &dyn KeyValueStorage,
    uid: Option<&str>,
    key: &str,
    direction: &str,
    detail: &str,
    at_ms: u64,
) {
    let mut log = get_conflict_log(store, uid);
    log.push(ConflictEntry {
        key: key.to_string(),
        direction: direction.to_string(),
        detail: detail.to_string(),
        at: at_ms,
    });
    if log.len() > MAX_CONFLICT_LOG {
        let drain_count = log.len() - MAX_CONFLICT_LOG;
        log.drain(..drain_count);
    }
    if let Ok(json) = serde_json::to_string(&log) {
        store.set(&conflict_storage_key(uid), &json);
    }
}

pub fn clear_conflicts(store: &dyn KeyValueStorage, uid: Option<&str>) {
    store.remove(&conflict_storage_key(uid));
}

/// Compute a stable content signature for any synced key.
/// For `"sections"`, uses `sections_signature`; for all other keys, uses `quick_hash` of JSON.
pub fn content_signature(key: &str, val: &Value) -> String {
    if key == "sections"
        && let Ok(env) = serde_json::from_value::<SectionsEnvelope>(val.clone())
    {
        return sections_signature(&env.sections);
    }
    serde_json::to_string(val)
        .map(|s| quick_hash(&s))
        .unwrap_or_default()
}

/// Determine whether `cloud_val` actually diverges in content from `local_val`.
/// For `"sections"`, compares `sections_signature` (ignoring server `updated_at` clock skew).
/// For all other keys, compares `quick_hash` of serialized JSON.
pub fn is_remote_content_changed(key: &str, local_val: &Value, cloud_val: &Value) -> bool {
    content_signature(key, local_val) != content_signature(key, cloud_val)
}

/// Return `true` only if the fetched cloud row differs from the last known cloud baseline.
pub fn is_cloud_changed_from_baseline(
    meta: &SyncMeta,
    cloud_sig: &str,
    cloud_updated_at_raw: &str,
    cloud_time_ms: u64,
) -> bool {
    if !meta.cloud_sig.is_empty() && !cloud_sig.is_empty() {
        return cloud_sig != meta.cloud_sig;
    }
    if !meta.cloud_updated_at_raw.is_empty()
        && !cloud_updated_at_raw.is_empty()
        && cloud_updated_at_raw == meta.cloud_updated_at_raw
    {
        return false;
    }
    meta.cloud_updated_at == 0 || cloud_time_ms > meta.cloud_updated_at
}

/// Decide how `sync_from_cloud` should reconcile local and cloud state using the three-way baseline.
pub fn decide_pull_action(
    has_local: bool,
    local_dirty: bool,
    local_sig: &str,
    cloud_sig: &str,
    meta: &SyncMeta,
    cloud_updated_at_raw: &str,
    cloud_time_ms: u64,
) -> PullAction {
    if !has_local {
        return PullAction::ApplyCloud;
    }
    if !local_sig.is_empty() && local_sig == cloud_sig {
        return PullAction::NoChange;
    }
    let cloud_changed =
        is_cloud_changed_from_baseline(meta, cloud_sig, cloud_updated_at_raw, cloud_time_ms);
    match (local_dirty, cloud_changed) {
        (true, false) => PullAction::KeepLocalDirty,
        (true, true) => PullAction::MergeDirtyWithCloud,
        (false, true) => PullAction::ApplyCloud,
        (false, false) => PullAction::PreserveLocalOverStaleCloud,
    }
}

/// Compute a strictly monotonic `(unix_ms, iso_utc)` pair for cloud row upserts.
pub fn next_monotonic_write_iso(now: u64, min_existing_ms: u64) -> (u64, String) {
    let ts = yaznot_core::models::bump_timestamp(min_existing_ms, now);
    (ts, unix_ms_to_iso(ts))
}

/// Returns `true` only if `incoming_sig` is genuinely new — different from `local_sig`
/// and NOT an echo of one of this client's recently pushed signatures.
pub fn should_apply_cloud_sig(
    local_sig: &str,
    incoming_sig: &str,
    recent_pushed_sigs: &[String],
) -> bool {
    !incoming_sig.is_empty()
        && incoming_sig != local_sig
        && !recent_pushed_sigs.iter().any(|s| s == incoming_sig)
}

/// Stateful offline-first sync coordinator holding `last_pushed` dedup hashes and a single-flight lock.
#[derive(Debug, Default)]
pub struct SyncEngine {
    last_pushed: HashMap<String, String>,
    syncing: bool,
}

impl SyncEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear_dedup_cache(&mut self) {
        self.last_pushed.clear();
    }

    /// Compute `quick_hash` of serialized JSON and check if it matches `last_pushed[key]`.
    pub fn is_unchanged_since_last_push(&self, key: &str, data: &Value) -> Option<String> {
        let json = serde_json::to_string(data).ok()?;
        let hash = quick_hash(&json);
        if self.last_pushed.get(key).map(String::as_str) == Some(hash.as_str()) {
            None
        } else {
            Some(hash)
        }
    }

    pub fn record_pushed_hash(&mut self, key: &str, hash: String) {
        self.last_pushed.insert(key.to_string(), hash);
    }

    pub async fn load_local(
        &self,
        uid: Option<&str>,
        key: &str,
    ) -> Result<Option<Value>, CloudError> {
        raw_get(&ns_key(uid, key)).await
    }

    pub async fn save_local(
        &self,
        store: &dyn KeyValueStorage,
        uid: Option<&str>,
        key: &str,
        data: &Value,
    ) -> Result<(), CloudError> {
        raw_set(&ns_key(uid, key), data).await?;
        let mut meta = get_meta(store, uid, key);
        meta.local_updated_at = now_ms();
        set_meta(store, uid, key, &meta);
        if key != "settings" && uid.is_some() {
            mark_dirty(store, uid, key);
        }
        Ok(())
    }

    pub async fn save(
        &mut self,
        cfg: &AppConfig,
        store: &dyn KeyValueStorage,
        uid: Option<&str>,
        key: &str,
        data: &Value,
    ) -> Result<SaveResult, CloudError> {
        raw_set(&ns_key(uid, key), data).await?;

        let mut meta = get_meta(store, uid, key);
        meta.local_updated_at = now_ms();
        set_meta(store, uid, key, &meta);

        if key == "settings" {
            return Ok(SaveResult {
                ok: true,
                synced: false,
                skipped: false,
                pending: false,
                no_user: false,
            });
        }

        let Some(uid_str) = uid else {
            return Ok(SaveResult {
                ok: true,
                synced: false,
                skipped: false,
                pending: false,
                no_user: true,
            });
        };

        let Some(hash) = self.is_unchanged_since_last_push(key, data) else {
            return Ok(SaveResult {
                ok: true,
                synced: true,
                skipped: true,
                pending: false,
                no_user: false,
            });
        };

        mark_dirty(store, Some(uid_str), key);

        let (write_ms, write_iso) = next_monotonic_write_iso(now_ms(), meta.cloud_updated_at);
        match kv_upsert(cfg, store, uid_str, key, data, &write_iso).await {
            Ok(server_iso) => {
                let final_iso = server_iso.unwrap_or(write_iso);
                let pushed_sig = content_signature(key, data);
                mark_clean(store, Some(uid_str), key);
                self.record_pushed_hash(key, hash);
                meta.cloud_sig = pushed_sig;
                meta.cloud_updated_at = parse_iso_ms(&final_iso).max(write_ms);
                meta.cloud_updated_at_raw = final_iso;
                set_meta(store, Some(uid_str), key, &meta);
                Ok(SaveResult {
                    ok: true,
                    synced: true,
                    skipped: false,
                    pending: false,
                    no_user: false,
                })
            }
            Err(_) => Ok(SaveResult {
                ok: true,
                synced: false,
                skipped: false,
                pending: true,
                no_user: false,
            }),
        }
    }

    /// Check cloud for updates without overwriting dirty local keys or racing with concurrent edits.
    pub async fn sync_from_cloud(
        &mut self,
        cfg: &AppConfig,
        store: &dyn KeyValueStorage,
        uid: &str,
        key: &str,
    ) -> Result<SyncFromCloudResult, CloudError> {
        if key == "settings" {
            let val = self.load_local(Some(uid), "settings").await?;
            return Ok(SyncFromCloudResult {
                ok: true,
                changed: false,
                value: val,
                needs_push: false,
            });
        }

        // Fetch cloud FIRST, then load fresh local state so edits made during the network call
        // are never clobbered by a stale pre-await snapshot.
        let cloud_res = kv_get(cfg, store, uid, key).await;
        let local_val = self.load_local(Some(uid), key).await.ok().flatten();
        let mut meta = get_meta(store, Some(uid), key);
        let local_dirty = is_dirty(store, Some(uid), key);

        match cloud_res {
            Ok(Some(cloud_row)) if !cloud_row.value.is_null() => {
                let cloud_time = parse_iso_ms(&cloud_row.updated_at);
                let cloud_sig = content_signature(key, &cloud_row.value);
                let local_sig = local_val
                    .as_ref()
                    .map(|lv| content_signature(key, lv))
                    .unwrap_or_default();
                let action = decide_pull_action(
                    local_val.is_some(),
                    local_dirty,
                    &local_sig,
                    &cloud_sig,
                    &meta,
                    &cloud_row.updated_at,
                    cloud_time,
                );

                match action {
                    PullAction::KeepLocalDirty => {
                        log_conflict(
                            store,
                            Some(uid),
                            key,
                            "local-dirty",
                            "yerel bekleyen degisiklik korundu",
                            now_ms(),
                        );
                        Ok(SyncFromCloudResult {
                            ok: true,
                            changed: false,
                            value: local_val,
                            needs_push: true,
                        })
                    }
                    PullAction::PreserveLocalOverStaleCloud => {
                        mark_dirty(store, Some(uid), key);
                        log_conflict(
                            store,
                            Some(uid),
                            key,
                            "local-wins",
                            "bulut degismedigi icin yerel degisiklik korundu",
                            now_ms(),
                        );
                        Ok(SyncFromCloudResult {
                            ok: true,
                            changed: false,
                            value: local_val,
                            needs_push: true,
                        })
                    }
                    PullAction::NoChange => {
                        meta.cloud_sig = cloud_sig;
                        meta.cloud_updated_at = meta.cloud_updated_at.max(cloud_time);
                        meta.cloud_updated_at_raw = cloud_row.updated_at;
                        set_meta(store, Some(uid), key, &meta);
                        if local_dirty {
                            mark_clean(store, Some(uid), key);
                        }
                        Ok(SyncFromCloudResult {
                            ok: true,
                            changed: false,
                            value: local_val,
                            needs_push: false,
                        })
                    }
                    PullAction::ApplyCloud => {
                        let had_local = local_val.is_some();
                        raw_set(&ns_key(Some(uid), key), &cloud_row.value).await?;
                        self.last_pushed.remove(key);
                        meta.cloud_sig = cloud_sig;
                        meta.cloud_updated_at = cloud_time;
                        meta.cloud_updated_at_raw = cloud_row.updated_at;
                        if meta.local_updated_at < cloud_time {
                            meta.local_updated_at = cloud_time;
                        }
                        set_meta(store, Some(uid), key, &meta);
                        if had_local {
                            log_conflict(
                                store,
                                Some(uid),
                                key,
                                "cloud-newer",
                                "bulut surumu yerele yazildi",
                                now_ms(),
                            );
                        }
                        Ok(SyncFromCloudResult {
                            ok: true,
                            changed: true,
                            value: Some(cloud_row.value),
                            needs_push: false,
                        })
                    }
                    PullAction::MergeDirtyWithCloud => {
                        let mut result_val = cloud_row.value.clone();
                        if let Some(lv) = local_val.as_ref() {
                            if key == "trash"
                                && let (Ok(le), Ok(ce)) = (
                                    serde_json::from_value::<TrashEnvelope>(lv.clone()),
                                    serde_json::from_value::<TrashEnvelope>(
                                        cloud_row.value.clone(),
                                    ),
                                )
                            {
                                let merged = merge_trash_lww(
                                    &le.items,
                                    &ce.items,
                                    now_ms(),
                                    30 * 24 * 60 * 60 * 1000,
                                );
                                if let Ok(v) = serde_json::to_value(TrashEnvelope { items: merged })
                                {
                                    result_val = v;
                                }
                            } else if key == "sections"
                                && let (Ok(le), Ok(ce)) = (
                                    serde_json::from_value::<SectionsEnvelope>(lv.clone()),
                                    serde_json::from_value::<SectionsEnvelope>(
                                        cloud_row.value.clone(),
                                    ),
                                )
                            {
                                let local_trash = self
                                    .load_local(Some(uid), "trash")
                                    .await
                                    .ok()
                                    .flatten()
                                    .and_then(|v| serde_json::from_value::<TrashEnvelope>(v).ok())
                                    .map(|t| t.items)
                                    .unwrap_or_default();
                                let cloud_trash = kv_get(cfg, store, uid, "trash")
                                    .await
                                    .ok()
                                    .flatten()
                                    .and_then(|r| {
                                        serde_json::from_value::<TrashEnvelope>(r.value).ok()
                                    })
                                    .map(|t| t.items)
                                    .unwrap_or_default();
                                let trash_items = if cloud_trash.is_empty() {
                                    local_trash
                                } else {
                                    let merged_trash = merge_trash_lww(
                                        &local_trash,
                                        &cloud_trash,
                                        now_ms(),
                                        30 * 24 * 60 * 60 * 1000,
                                    );
                                    if let Ok(tv) = serde_json::to_value(TrashEnvelope {
                                        items: merged_trash.clone(),
                                    }) {
                                        let _ = raw_set(&ns_key(Some(uid), "trash"), &tv).await;
                                    }
                                    merged_trash
                                };
                                let merged =
                                    merge_sections_lww(&le.sections, &ce.sections, &trash_items);
                                if let Ok(v) =
                                    serde_json::to_value(SectionsEnvelope { sections: merged })
                                {
                                    result_val = v;
                                }
                            } else {
                                // Unknown key with pending local edits: preserve local over cloud.
                                result_val = lv.clone();
                            }
                        }
                        let merged_sig = content_signature(key, &result_val);
                        let changed = merged_sig != local_sig;
                        if changed {
                            raw_set(&ns_key(Some(uid), key), &result_val).await?;
                            self.last_pushed.remove(key);
                            log_conflict(
                                store,
                                Some(uid),
                                key,
                                "merged",
                                "bulut ve yerel degisiklikler birlestirildi",
                                now_ms(),
                            );
                        }
                        // Keep dirty so merged result is pushed back to cloud.
                        mark_dirty(store, Some(uid), key);
                        meta.cloud_sig = cloud_sig;
                        meta.cloud_updated_at = meta.cloud_updated_at.max(cloud_time);
                        meta.cloud_updated_at_raw = cloud_row.updated_at;
                        set_meta(store, Some(uid), key, &meta);
                        Ok(SyncFromCloudResult {
                            ok: true,
                            changed,
                            value: Some(result_val),
                            needs_push: true,
                        })
                    }
                }
            }
            Ok(_) => Ok(SyncFromCloudResult {
                ok: true,
                changed: false,
                needs_push: local_val.is_some() && local_dirty,
                value: local_val,
            }),
            Err(_) => Ok(SyncFromCloudResult {
                ok: false,
                changed: false,
                needs_push: false,
                value: local_val,
            }),
        }
    }

    pub async fn load(
        &mut self,
        cfg: &AppConfig,
        store: &dyn KeyValueStorage,
        uid: Option<&str>,
        key: &str,
    ) -> Result<Option<Value>, CloudError> {
        if key == "settings" {
            return self.load_local(uid, "settings").await;
        }

        let local_val = self.load_local(uid, key).await.ok().flatten();
        if let Some(uid_str) = uid {
            let sync_res = self.sync_from_cloud(cfg, store, uid_str, key).await?;
            if sync_res.value.is_some() {
                return Ok(sync_res.value);
            }
        }

        if local_val.is_some() {
            return Ok(local_val);
        }

        if native_bridge::is_available()
            && let Ok(legacy_val) = native_bridge::load_legacy(key).await
            && !legacy_val.is_null()
        {
            raw_set(&ns_key(uid, key), &legacy_val).await?;
            let mut m = get_meta(store, uid, key);
            m.local_updated_at = now_ms();
            set_meta(store, uid, key, &m);
            if uid.is_some() {
                mark_dirty(store, uid, key);
            }
            return Ok(Some(legacy_val));
        }

        Ok(None)
    }

    /// Flush all dirty keys for `uid` to Supabase, logging `local-wins` conflicts if cloud changed.
    pub async fn sync_dirty_keys(
        &mut self,
        cfg: &AppConfig,
        store: &dyn KeyValueStorage,
        uid: &str,
    ) -> Result<bool, CloudError> {
        if self.syncing {
            return Ok(false);
        }
        self.syncing = true;

        let res = self.sync_dirty_keys_inner(cfg, store, uid).await;
        self.syncing = false;
        res
    }

    async fn sync_dirty_keys_inner(
        &mut self,
        cfg: &AppConfig,
        store: &dyn KeyValueStorage,
        uid: &str,
    ) -> Result<bool, CloudError> {
        let mut keys = get_dirty_keys(store, Some(uid));
        keys.sort_by_key(|k| match k.as_str() {
            "trash" => 0,
            "sections" => 1,
            _ => 2,
        });
        let mut any_changed = false;
        for key in keys {
            if key == "settings" {
                mark_clean(store, Some(uid), &key);
                continue;
            }
            // Fetch cloud FIRST, then load fresh local state so concurrent local edits are not lost.
            let cloud_res = kv_get(cfg, store, uid, &key).await;
            let Some(mut local_val) = self.load_local(Some(uid), &key).await.ok().flatten() else {
                mark_clean(store, Some(uid), &key);
                continue;
            };
            let mut meta = get_meta(store, Some(uid), &key);
            let local_sig = content_signature(&key, &local_val);
            let mut cloud_time_seen: u64 = 0;

            if let Ok(Some(cloud_row)) = cloud_res {
                let cloud_time = parse_iso_ms(&cloud_row.updated_at);
                let cloud_sig = content_signature(&key, &cloud_row.value);
                cloud_time_seen = cloud_time;

                if cloud_sig == local_sig {
                    meta.cloud_sig = cloud_sig;
                    meta.cloud_updated_at = meta.cloud_updated_at.max(cloud_time);
                    meta.cloud_updated_at_raw = cloud_row.updated_at;
                    set_meta(store, Some(uid), &key, &meta);
                    mark_clean(store, Some(uid), &key);
                    continue;
                }

                if is_cloud_changed_from_baseline(
                    &meta,
                    &cloud_sig,
                    &cloud_row.updated_at,
                    cloud_time,
                ) {
                    if key == "trash"
                        && let (Ok(le), Ok(ce)) = (
                            serde_json::from_value::<TrashEnvelope>(local_val.clone()),
                            serde_json::from_value::<TrashEnvelope>(cloud_row.value.clone()),
                        )
                    {
                        let merged = merge_trash_lww(
                            &le.items,
                            &ce.items,
                            now_ms(),
                            30 * 24 * 60 * 60 * 1000,
                        );
                        if let Ok(v) = serde_json::to_value(TrashEnvelope { items: merged })
                            && content_signature(&key, &v) != local_sig
                        {
                            local_val = v;
                            any_changed = true;
                            let _ = raw_set(&ns_key(Some(uid), &key), &local_val).await;
                        }
                    } else if key == "sections"
                        && let (Ok(le), Ok(ce)) = (
                            serde_json::from_value::<SectionsEnvelope>(local_val.clone()),
                            serde_json::from_value::<SectionsEnvelope>(cloud_row.value.clone()),
                        )
                    {
                        let local_trash = self
                            .load_local(Some(uid), "trash")
                            .await
                            .ok()
                            .flatten()
                            .and_then(|v| serde_json::from_value::<TrashEnvelope>(v).ok())
                            .map(|t| t.items)
                            .unwrap_or_default();
                        let cloud_trash = kv_get(cfg, store, uid, "trash")
                            .await
                            .ok()
                            .flatten()
                            .and_then(|r| serde_json::from_value::<TrashEnvelope>(r.value).ok())
                            .map(|t| t.items)
                            .unwrap_or_default();
                        let trash_items = if cloud_trash.is_empty() {
                            local_trash
                        } else {
                            let merged_trash = merge_trash_lww(
                                &local_trash,
                                &cloud_trash,
                                now_ms(),
                                30 * 24 * 60 * 60 * 1000,
                            );
                            if let Ok(tv) = serde_json::to_value(TrashEnvelope {
                                items: merged_trash.clone(),
                            }) {
                                let _ = raw_set(&ns_key(Some(uid), "trash"), &tv).await;
                            }
                            merged_trash
                        };
                        let merged = merge_sections_lww(&le.sections, &ce.sections, &trash_items);
                        if let Ok(v) = serde_json::to_value(SectionsEnvelope { sections: merged })
                            && content_signature(&key, &v) != local_sig
                        {
                            local_val = v;
                            any_changed = true;
                            let _ = raw_set(&ns_key(Some(uid), &key), &local_val).await;
                            log_conflict(
                                store,
                                Some(uid),
                                &key,
                                "merged",
                                "bulut ve yerel degisiklikler birlestirildi",
                                now_ms(),
                            );
                        }
                    }
                }
            }

            let pushed_sig = content_signature(&key, &local_val);
            let (write_ms, write_iso) =
                next_monotonic_write_iso(now_ms(), meta.cloud_updated_at.max(cloud_time_seen));
            let server_iso = kv_upsert(cfg, store, uid, &key, &local_val, &write_iso).await?;
            let final_iso = server_iso.unwrap_or(write_iso);
            if let Ok(json) = serde_json::to_string(&local_val) {
                self.record_pushed_hash(&key, quick_hash(&json));
            }
            let mut m = get_meta(store, Some(uid), &key);
            m.cloud_sig = pushed_sig.clone();
            m.cloud_updated_at = parse_iso_ms(&final_iso).max(write_ms);
            m.cloud_updated_at_raw = final_iso;
            set_meta(store, Some(uid), &key, &m);

            // Only clear the dirty flag if IDB still holds the exact snapshot we just uploaded.
            let latest_sig = self
                .load_local(Some(uid), &key)
                .await
                .ok()
                .flatten()
                .map(|lv| content_signature(&key, &lv));
            if latest_sig.as_deref() == Some(pushed_sig.as_str()) {
                mark_clean(store, Some(uid), &key);
            }
        }
        Ok(any_changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::MemoryStorage;
    use serde_json::json;

    #[test]
    fn test_dirty_keys_and_meta_timestamps() {
        let store = MemoryStorage::new();
        let uid = Some("u1");

        assert!(!is_dirty(&store, uid, "sections"));
        mark_dirty(&store, uid, "sections");
        mark_dirty(&store, uid, "sections"); // idempotent
        mark_dirty(&store, uid, "trash");
        assert_eq!(
            get_dirty_keys(&store, uid),
            vec!["sections".to_string(), "trash".to_string()]
        );
        assert!(is_dirty(&store, uid, "sections"));

        mark_clean(&store, uid, "sections");
        assert!(!is_dirty(&store, uid, "sections"));
        assert_eq!(get_dirty_keys(&store, uid), vec!["trash".to_string()]);

        let meta = SyncMeta {
            local_updated_at: 1234,
            cloud_updated_at: 1200,
            cloud_sig: String::new(),
            cloud_updated_at_raw: String::new(),
        };
        set_meta(&store, uid, "sections", &meta);
        assert_eq!(
            meta_storage_key(uid, "sections"),
            "yaznot_meta_u/u1/sections"
        );
        assert_eq!(get_meta(&store, uid, "sections"), meta);
    }

    #[test]
    fn test_conflict_log_max_50() {
        let store = MemoryStorage::new();
        let uid = Some("u1");
        for i in 0..65 {
            log_conflict(&store, uid, "sections", "local-wins", &format!("d{i}"), i);
        }
        let log = get_conflict_log(&store, uid);
        assert_eq!(log.len(), 50);
        assert_eq!(log[0].at, 15);
        assert_eq!(log[49].at, 64);

        clear_conflicts(&store, uid);
        assert!(get_conflict_log(&store, uid).is_empty());
    }

    #[test]
    fn test_quick_hash_dedup() {
        let mut engine = SyncEngine::new();
        let data = json!({ "sections": [{ "id": "s1", "name": "Notlar" }] });
        let hash = engine
            .is_unchanged_since_last_push("sections", &data)
            .expect("first push should not be skipped");
        engine.record_pushed_hash("sections", hash);

        assert!(
            engine
                .is_unchanged_since_last_push("sections", &data)
                .is_none()
        );

        let modified = json!({ "sections": [{ "id": "s1", "name": "Notlar 2" }] });
        assert!(
            engine
                .is_unchanged_since_last_push("sections", &modified)
                .is_some()
        );
    }

    #[test]
    fn test_self_echo_and_clock_skew_not_treated_as_remote_change() {
        let local = json!({
            "sections": [{
                "id": "s1",
                "name": "Notlar",
                "icon": "📝",
                "viewType": "list",
                "structure": "flat",
                "hidden": false,
                "sortOrder": 0,
                "items": [{
                    "id": "i1",
                    "title": "Test",
                    "content": "<p>Merhaba</p>",
                    "updatedAt": 1000
                }]
            }]
        });
        let echoed = local.clone();
        // Even if server timestamp differed from client clock, identical content is NOT a remote change.
        assert!(!is_remote_content_changed("sections", &local, &echoed));

        let remote_newer = json!({
            "sections": [{
                "id": "s1",
                "name": "Notlar",
                "icon": "📝",
                "viewType": "list",
                "structure": "flat",
                "hidden": false,
                "sortOrder": 0,
                "items": [{
                    "id": "i1",
                    "title": "Test",
                    "content": "<p>Merhaba dünya</p>",
                    "updatedAt": 2000
                }]
            }]
        });
        assert!(is_remote_content_changed("sections", &local, &remote_newer));

        // Echoed signature must be suppressed even if local moved on slightly.
        let recent = vec!["sig_a".to_string(), "sig_b".to_string()];
        assert!(!should_apply_cloud_sig("sig_c", "sig_b", &recent));
        assert!(!should_apply_cloud_sig("sig_c", "sig_c", &recent));
        assert!(should_apply_cloud_sig("sig_c", "sig_remote", &recent));
    }

    #[test]
    fn test_sync_meta_backwards_compat_deserialization() {
        let legacy = r#"{"localUpdatedAt":100,"cloudUpdatedAt":90}"#;
        let meta: SyncMeta = serde_json::from_str(legacy).expect("legacy SyncMeta parses");
        assert_eq!(meta.local_updated_at, 100);
        assert_eq!(meta.cloud_updated_at, 90);
        assert!(meta.cloud_sig.is_empty());
        assert!(meta.cloud_updated_at_raw.is_empty());
    }

    #[test]
    fn test_three_way_baseline_fast_forward_vs_genuine_remote_change() {
        let meta = SyncMeta {
            local_updated_at: 1000,
            cloud_updated_at: 1000,
            cloud_sig: "sig_base".to_string(),
            cloud_updated_at_raw: "2026-12-27T10:00:00.000Z".to_string(),
        };
        // Same signature even with newer server timestamp -> NOT changed (own echo / clock skew).
        assert!(!is_cloud_changed_from_baseline(
            &meta,
            "sig_base",
            "2026-12-27T12:00:00.000Z",
            9_999_999
        ));
        // Different signature -> genuinely changed remotely.
        assert!(is_cloud_changed_from_baseline(
            &meta,
            "sig_remote",
            "2026-12-27T10:00:00.000Z",
            1000
        ));
        // Fallback when cloud_sig is empty: matching raw ISO means unchanged.
        let legacy_meta = SyncMeta {
            local_updated_at: 1000,
            cloud_updated_at: 1000,
            cloud_sig: String::new(),
            cloud_updated_at_raw: "2026-12-27T10:00:00.000Z".to_string(),
        };
        assert!(!is_cloud_changed_from_baseline(
            &legacy_meta,
            "",
            "2026-12-27T10:00:00.000Z",
            9_999_999
        ));
    }

    #[test]
    fn test_decide_pull_action_all_branches_including_clock_skew_and_unflagged_local_edit() {
        let meta = SyncMeta {
            local_updated_at: 1000,
            cloud_updated_at: 1000,
            cloud_sig: "sig_base".to_string(),
            cloud_updated_at_raw: "2026-12-27T10:00:00.000Z".to_string(),
        };
        assert_eq!(
            decide_pull_action(false, false, "", "sig_base", &meta, "", 1000),
            PullAction::ApplyCloud
        );
        assert_eq!(
            decide_pull_action(true, true, "sig_base", "sig_base", &meta, "", 2000),
            PullAction::NoChange
        );
        assert_eq!(
            decide_pull_action(true, true, "sig_local", "sig_base", &meta, "", 2000),
            PullAction::KeepLocalDirty
        );
        assert_eq!(
            decide_pull_action(true, true, "sig_local", "sig_remote", &meta, "", 2000),
            PullAction::MergeDirtyWithCloud
        );
        assert_eq!(
            decide_pull_action(true, false, "sig_base", "sig_remote", &meta, "", 2000),
            PullAction::ApplyCloud
        );
        // Unflagged local edit with unchanged cloud baseline must NEVER be overwritten.
        assert_eq!(
            decide_pull_action(true, false, "sig_local", "sig_base", &meta, "", 2000),
            PullAction::PreserveLocalOverStaleCloud
        );
    }

    #[test]
    fn test_next_monotonic_write_iso_never_goes_backwards() {
        let (ts, iso) = next_monotonic_write_iso(1_700_000_000_000, 1_700_000_005_000);
        assert_eq!(ts, 1_700_000_005_001);
        assert_eq!(parse_iso_ms(&iso), ts);
    }
}
