//! Pure-Rust multi-account session vault matching `ui/cloud-api.js` `localStorage` keys.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const AUTH_STORAGE_KEY: &str = "yaznot-auth";
pub const ACTIVE_TOKEN_KEY: &str = "yaznot_auth_active_token";
pub const AUTH_AUX_PREFIX: &str = "yaznot_auth_aux:";
pub const ACCOUNTS_KEY: &str = "yaznot_accounts_v1";
pub const ACCOUNT_TOKEN_PREFIX: &str = "yaznot_account_token_";
pub const SESSION_KEY: &str = "yaznot_session";
pub const LAST_UID_KEY: &str = "yaznot_last_uid";
pub const LEGACY_OWNER_KEY: &str = "yaznot_legacy_owner";

/// Abstraction over `window.localStorage` so vault & sync logic are unit-testable on host.
pub trait KeyValueStorage {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str) -> bool;
    fn remove(&self, key: &str);
    fn keys(&self) -> Vec<String>;
}

/// Browser `window.localStorage` backend.
pub struct WebLocalStorage;

impl KeyValueStorage for WebLocalStorage {
    fn get(&self, key: &str) -> Option<String> {
        let storage = web_sys::window()?.local_storage().ok()??;
        storage.get_item(key).ok()?
    }

    fn set(&self, key: &str, value: &str) -> bool {
        let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
            return false;
        };
        storage.set_item(key, value).is_ok()
    }

    fn remove(&self, key: &str) {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.remove_item(key);
        }
    }

    fn keys(&self) -> Vec<String> {
        let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
            return Vec::new();
        };
        let len = storage.length().unwrap_or(0);
        let mut out = Vec::with_capacity(len as usize);
        for i in 0..len {
            if let Ok(Some(k)) = storage.key(i) {
                out.push(k);
            }
        }
        out
    }
}

/// In-memory `KeyValueStorage` for host unit tests.
#[derive(Debug, Default)]
pub struct MemoryStorage {
    map: RefCell<BTreeMap<String, String>>,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyValueStorage for MemoryStorage {
    fn get(&self, key: &str) -> Option<String> {
        self.map.borrow().get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> bool {
        self.map
            .borrow_mut()
            .insert(key.to_string(), value.to_string());
        true
    }

    fn remove(&self, key: &str) {
        self.map.borrow_mut().remove(key);
    }

    fn keys(&self) -> Vec<String> {
        self.map.borrow().keys().cloned().collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SessionUser {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub user_metadata: Value,
    #[serde(default)]
    pub app_metadata: Value,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Session {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: String,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub expires_in: Option<u64>,
    #[serde(default)]
    pub token_type: Option<String>,
    pub user: SessionUser,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountMeta {
    pub uid: String,
    pub email: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_at: Option<u64>,
    pub last_used_at: u64,
    #[serde(default, skip_deserializing)]
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AccountsRegistry {
    #[serde(default = "default_registry_version")]
    pub version: u32,
    #[serde(default)]
    pub active_uid: Option<String>,
    #[serde(default)]
    pub accounts: Vec<AccountMeta>,
}

fn default_registry_version() -> u32 {
    1
}

impl Default for AccountsRegistry {
    fn default() -> Self {
        Self {
            version: 1,
            active_uid: None,
            accounts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionRecord {
    pub email: Option<String>,
    pub uid: String,
    pub saved_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitchResult {
    Same,
    Switched,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveResult {
    RemovedInactive,
    SignedOutActive { next_uid: Option<String> },
}

/// Parse a raw JSON session string, requiring non-empty `access_token` and `user.id`.
pub fn parse_session(raw: &str) -> Option<Session> {
    let s: Session = serde_json::from_str(raw).ok()?;
    if s.access_token.is_empty() || s.user.id.is_empty() {
        return None;
    }
    Some(s)
}

/// Extract display metadata from a `Session`.
pub fn session_meta(session: &Session) -> AccountMeta {
    let u = &session.user;
    let email = u.email.clone().unwrap_or_default();
    let user_meta = u.user_metadata.as_object();
    let name = user_meta
        .and_then(|m| m.get("full_name").or_else(|| m.get("name")))
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| email.split('@').next().unwrap_or("").to_string());
    let avatar_url = user_meta
        .and_then(|m| m.get("avatar_url").or_else(|| m.get("picture")))
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty());
    let provider = u
        .app_metadata
        .as_object()
        .and_then(|m| m.get("provider"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|s| !s.is_empty());

    AccountMeta {
        uid: u.id.clone(),
        email,
        name,
        avatar_url,
        provider,
        added_at: None,
        last_used_at: 0,
        active: false,
    }
}

pub fn load_accounts_registry(store: &dyn KeyValueStorage) -> AccountsRegistry {
    if let Some(raw) = store.get(ACCOUNTS_KEY)
        && let Ok(mut reg) = serde_json::from_str::<AccountsRegistry>(&raw) {
            reg.accounts.retain(|a| !a.uid.is_empty());
            return reg;
        }
    AccountsRegistry::default()
}

pub fn save_accounts_registry(store: &dyn KeyValueStorage, reg: &AccountsRegistry) {
    if let Ok(json) = serde_json::to_string(reg) {
        store.set(ACCOUNTS_KEY, &json);
    }
}

pub fn load_active_session(store: &dyn KeyValueStorage) -> Option<Session> {
    store.get(ACTIVE_TOKEN_KEY).and_then(|r| parse_session(&r))
}

pub fn load_account_session(store: &dyn KeyValueStorage, uid: &str) -> Option<Session> {
    store
        .get(&format!("{ACCOUNT_TOKEN_PREFIX}{uid}"))
        .and_then(|r| parse_session(&r))
}

pub fn get_session_record(store: &dyn KeyValueStorage) -> Option<SessionRecord> {
    let raw = store.get(SESSION_KEY)?;
    let rec: SessionRecord = serde_json::from_str(&raw).ok()?;
    if rec.uid.is_empty() {
        None
    } else {
        Some(rec)
    }
}

fn save_session_record(
    store: &dyn KeyValueStorage,
    session: &Session,
    now_ms: u64,
) -> AccountMeta {
    let mut rec = session_meta(session);
    let session_rec = SessionRecord {
        email: if rec.email.is_empty() {
            None
        } else {
            Some(rec.email.clone())
        },
        uid: rec.uid.clone(),
        saved_at: now_ms,
    };
    if let Ok(json) = serde_json::to_string(&session_rec) {
        store.set(SESSION_KEY, &json);
    }
    store.set(LAST_UID_KEY, &rec.uid);

    let mut reg = load_accounts_registry(store);
    if let Some(existing) = reg.accounts.iter_mut().find(|a| a.uid == rec.uid) {
        if !rec.email.is_empty() {
            existing.email = rec.email.clone();
        }
        if !rec.name.is_empty() {
            existing.name = rec.name.clone();
        }
        if rec.avatar_url.is_some() {
            existing.avatar_url = rec.avatar_url.clone();
        }
        if rec.provider.is_some() {
            existing.provider = rec.provider.clone();
        }
        existing.last_used_at = now_ms;
    } else {
        rec.added_at = Some(now_ms);
        rec.last_used_at = now_ms;
        reg.accounts.push(rec.clone());
    }
    reg.active_uid = Some(rec.uid.clone());
    save_accounts_registry(store, &reg);
    rec
}

/// Persist `session` as the active token and into its per-account vault slot.
pub fn archive_session(
    store: &dyn KeyValueStorage,
    session: &Session,
    now_ms: u64,
) -> Option<AccountMeta> {
    if session.access_token.is_empty() || session.user.id.is_empty() {
        return None;
    }
    let raw = serde_json::to_string(session).ok()?;
    store.set(ACTIVE_TOKEN_KEY, &raw);
    store.set(&format!("{ACCOUNT_TOKEN_PREFIX}{}", session.user.id), &raw);
    Some(save_session_record(store, session, now_ms))
}

/// List all accounts with valid stored sessions, active account first, then `last_used_at` desc.
pub fn list_accounts(store: &dyn KeyValueStorage, active_uid: Option<&str>) -> Vec<AccountMeta> {
    let reg = load_accounts_registry(store);
    let active_id = active_uid.or(reg.active_uid.as_deref());
    let mut out: Vec<AccountMeta> = reg
        .accounts
        .into_iter()
        .filter(|acc| load_account_session(store, &acc.uid).is_some())
        .map(|mut acc| {
            acc.active = active_id == Some(acc.uid.as_str());
            acc
        })
        .collect();

    out.sort_by(|a, b| {
        b.active
            .cmp(&a.active)
            .then_with(|| b.last_used_at.cmp(&a.last_used_at))
    });
    out
}

fn extract_supabase_ref(supabase_url: &str) -> Option<&str> {
    let after_scheme = supabase_url
        .split("://")
        .nth(1)
        .unwrap_or(supabase_url);
    let host = after_scheme.split('/').next()?.split(':').next()?;
    let first = host.split('.').next()?;
    if first.is_empty() {
        None
    } else {
        Some(first)
    }
}

/// Migrate legacy single-session key (`sb-<ref>-auth-token` or `supabase.auth.token`) into the vault.
pub fn migrate_legacy_auth_token(store: &dyn KeyValueStorage, supabase_url: &str, now_ms: u64) {
    if store.get(ACTIVE_TOKEN_KEY).is_some() {
        return;
    }
    let preferred = extract_supabase_ref(supabase_url).map(|r| format!("sb-{r}-auth-token"));
    let mut keys = store.keys();
    if let Some(ref pref) = preferred {
        if !keys.iter().any(|k| k == pref) {
            keys.insert(0, pref.clone());
        } else if let Some(pos) = keys.iter().position(|k| k == pref) {
            keys.remove(pos);
            keys.insert(0, pref.clone());
        }
    }

    for key in keys {
        if key.is_empty() || key == ACTIVE_TOKEN_KEY || key.starts_with(AUTH_AUX_PREFIX) {
            continue;
        }
        if !key.contains("auth-token") && key != "supabase.auth.token" {
            continue;
        }
        let Some(raw) = store.get(&key) else {
            continue;
        };
        let Some(session) = parse_session(&raw) else {
            continue;
        };
        store.set(ACTIVE_TOKEN_KEY, &raw);
        let _ = archive_session(store, &session, now_ms);
        store.remove(&key);
        return;
    }
}

fn pick_next_account(store: &dyn KeyValueStorage, reg: &AccountsRegistry) -> Option<AccountMeta> {
    reg.accounts
        .iter()
        .filter(|acc| load_account_session(store, &acc.uid).is_some())
        .max_by_key(|acc| acc.last_used_at)
        .cloned()
}

fn activate_account(store: &dyn KeyValueStorage, uid: &str, now_ms: u64) -> bool {
    let Some(raw) = store.get(&format!("{ACCOUNT_TOKEN_PREFIX}{uid}")) else {
        return false;
    };
    let Some(session) = parse_session(&raw) else {
        return false;
    };
    store.set(ACTIVE_TOKEN_KEY, &raw);
    let mut reg = load_accounts_registry(store);
    reg.active_uid = Some(uid.to_string());
    if let Some(acc) = reg.accounts.iter_mut().find(|a| a.uid == uid) {
        acc.last_used_at = now_ms;
    }
    save_accounts_registry(store, &reg);
    save_session_record(store, &session, now_ms);
    store.set(LAST_UID_KEY, uid);
    true
}

/// Resolve the initial active UID on app startup (migrating legacy tokens or restoring most recent account).
pub fn resolve_initial_active_uid(
    store: &dyn KeyValueStorage,
    supabase_url: &str,
    now_ms: u64,
) -> Option<String> {
    migrate_legacy_auth_token(store, supabase_url, now_ms);
    if let Some(session) = load_active_session(store) {
        archive_session(store, &session, now_ms);
        return Some(session.user.id);
    }

    let mut reg = load_accounts_registry(store);
    if let Some(next) = pick_next_account(store, &reg)
        && activate_account(store, &next.uid, now_ms) {
            return Some(next.uid);
        }
    if reg.active_uid.is_some() {
        reg.active_uid = None;
        save_accounts_registry(store, &reg);
    }
    None
}

/// Switch active account in the vault to `uid`.
pub fn switch_account_vault(
    store: &dyn KeyValueStorage,
    uid: &str,
    now_ms: u64,
) -> Result<SwitchResult, String> {
    let mut reg = load_accounts_registry(store);
    if !reg.accounts.iter().any(|a| a.uid == uid) {
        return Err("Hesap bulunamadı.".to_string());
    }
    let Some(target_raw) = store.get(&format!("{ACCOUNT_TOKEN_PREFIX}{uid}")) else {
        return Err("Bu hesabın oturumu bulunamadı. Yeniden giriş yapman gerekiyor.".to_string());
    };
    let Some(target_session) = parse_session(&target_raw) else {
        return Err("Bu hesabın oturumu bulunamadı. Yeniden giriş yapman gerekiyor.".to_string());
    };

    if reg.active_uid.as_deref() == Some(uid) && load_active_session(store).is_some() {
        return Ok(SwitchResult::Same);
    }

    store.set(ACTIVE_TOKEN_KEY, &target_raw);
    reg.active_uid = Some(uid.to_string());
    if let Some(acc) = reg.accounts.iter_mut().find(|a| a.uid == uid) {
        acc.last_used_at = now_ms;
    }
    save_accounts_registry(store, &reg);
    save_session_record(store, &target_session, now_ms);
    store.set(LAST_UID_KEY, uid);
    Ok(SwitchResult::Switched)
}

/// Sign out the currently active account from the vault and activate the next available account (if any).
pub fn sign_out_vault(store: &dyn KeyValueStorage, now_ms: u64) -> Option<String> {
    let mut reg = load_accounts_registry(store);
    let active_uid = reg.active_uid.clone();
    store.remove(ACTIVE_TOKEN_KEY);
    if let Some(ref uid) = active_uid {
        store.remove(&format!("{ACCOUNT_TOKEN_PREFIX}{uid}"));
        reg.accounts.retain(|a| a.uid != *uid);
    }
    reg.active_uid = None;
    save_accounts_registry(store, &reg);
    store.remove(SESSION_KEY);

    if let Some(next) = pick_next_account(store, &reg)
        && activate_account(store, &next.uid, now_ms) {
            return Some(next.uid);
        }

    store.remove(LAST_UID_KEY);
    None
}

/// Remove an account from the vault. If it is the active account, signs it out and switches to next.
pub fn remove_account_vault(
    store: &dyn KeyValueStorage,
    uid: &str,
    now_ms: u64,
) -> Result<RemoveResult, String> {
    let mut reg = load_accounts_registry(store);
    if !reg.accounts.iter().any(|a| a.uid == uid) {
        return Err("Hesap bulunamadı.".to_string());
    }
    if reg.active_uid.as_deref() == Some(uid) {
        let next_uid = sign_out_vault(store, now_ms);
        return Ok(RemoveResult::SignedOutActive { next_uid });
    }
    store.remove(&format!("{ACCOUNT_TOKEN_PREFIX}{uid}"));
    reg.accounts.retain(|a| a.uid != uid);
    save_accounts_registry(store, &reg);
    Ok(RemoveResult::RemovedInactive)
}

/// Clear all accounts and active session from the vault.
pub fn sign_out_all_vault(store: &dyn KeyValueStorage) {
    store.remove(ACTIVE_TOKEN_KEY);
    let mut reg = load_accounts_registry(store);
    for acc in &reg.accounts {
        store.remove(&format!("{ACCOUNT_TOKEN_PREFIX}{}", acc.uid));
    }
    reg.accounts.clear();
    reg.active_uid = None;
    save_accounts_registry(store, &reg);
    store.remove(SESSION_KEY);
    store.remove(LAST_UID_KEY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_session(uid: &str, email: &str, name: &str) -> Session {
        Session {
            access_token: format!("tok_{uid}"),
            refresh_token: format!("ref_{uid}"),
            expires_at: Some(9_999_999_999),
            expires_in: Some(3600),
            token_type: Some("bearer".to_string()),
            user: SessionUser {
                id: uid.to_string(),
                email: Some(email.to_string()),
                user_metadata: json!({ "full_name": name }),
                app_metadata: json!({ "provider": "email" }),
                extra: HashMap::new(),
            },
            extra: HashMap::new(),
        }
    }

    #[test]
    fn test_legacy_auth_token_migration() {
        let store = MemoryStorage::new();
        let legacy_session = make_session("u1", "ali@example.com", "Ali");
        store.set(
            "sb-myproj-auth-token",
            &serde_json::to_string(&legacy_session).unwrap(),
        );
        // Invalid token should be ignored.
        store.set("sb-bad-auth-token", "{\"access_token\":\"\"}");

        let active = resolve_initial_active_uid(&store, "https://myproj.supabase.co", 1000);
        assert_eq!(active.as_deref(), Some("u1"));
        assert!(store.get("sb-myproj-auth-token").is_none());
        assert!(store.get(ACTIVE_TOKEN_KEY).is_some());
        assert!(store.get(&format!("{ACCOUNT_TOKEN_PREFIX}u1")).is_some());
        assert_eq!(store.get(LAST_UID_KEY).as_deref(), Some("u1"));

        let accounts = list_accounts(&store, active.as_deref());
        assert_eq!(accounts.len(), 1);
        assert!(accounts[0].active);
        assert_eq!(accounts[0].email, "ali@example.com");
    }

    #[test]
    fn test_multi_account_switch_and_remove() {
        let store = MemoryStorage::new();
        let s1 = make_session("u1", "one@example.com", "One");
        let s2 = make_session("u2", "two@example.com", "Two");
        let s3 = make_session("u3", "three@example.com", "Three");

        archive_session(&store, &s1, 1000).unwrap();
        archive_session(&store, &s2, 2000).unwrap();
        archive_session(&store, &s3, 3000).unwrap();

        let accounts = list_accounts(&store, Some("u3"));
        assert_eq!(accounts.len(), 3);
        assert_eq!(accounts[0].uid, "u3");
        assert!(accounts[0].active);
        assert_eq!(accounts[1].uid, "u2");
        assert_eq!(accounts[2].uid, "u1");

        // Switch to u1
        assert_eq!(
            switch_account_vault(&store, "u1", 4000).unwrap(),
            SwitchResult::Switched
        );
        assert_eq!(
            switch_account_vault(&store, "u1", 4001).unwrap(),
            SwitchResult::Same
        );
        assert_eq!(
            load_active_session(&store).unwrap().user.id,
            "u1"
        );

        // Remove inactive u2
        assert_eq!(
            remove_account_vault(&store, "u2", 5000).unwrap(),
            RemoveResult::RemovedInactive
        );
        assert!(store.get(&format!("{ACCOUNT_TOKEN_PREFIX}u2")).is_none());
        assert_eq!(list_accounts(&store, Some("u1")).len(), 2);

        // Remove active u1 -> falls back to u3 (highest lastUsedAt among remaining)
        assert_eq!(
            remove_account_vault(&store, "u1", 6000).unwrap(),
            RemoveResult::SignedOutActive {
                next_uid: Some("u3".to_string())
            }
        );
        assert_eq!(
            load_active_session(&store).unwrap().user.id,
            "u3"
        );

        // Sign out last account u3 -> clears everything
        assert_eq!(sign_out_vault(&store, 7000), None);
        assert!(load_active_session(&store).is_none());
        assert!(store.get(LAST_UID_KEY).is_none());
        assert!(list_accounts(&store, None).is_empty());
    }
}
