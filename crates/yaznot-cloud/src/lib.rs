//! Pure-Rust cloud, auth, session vault, IndexedDB, offline-first sync, and Tauri bridge for YazNot.

#![forbid(unsafe_code)]

pub mod auth;
pub mod config;
pub mod idb;
pub mod js_err;
pub mod native_bridge;
pub mod rest;
pub mod sync;
pub mod vault;
