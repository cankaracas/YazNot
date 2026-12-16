# Changelog

All notable changes to this project are documented here.

## [Unreleased]

### Changed

- Consolidated the local project directories into `C:\yaznot` and removed stale/sensitive local environment artefacts.
- Rewrote `README.md`, `README.tr.md`, `docs/USER-GUIDE.tr.md`, `docs/USER-GUIDE.md`, and `vercel/` landing copy in natural, fluent Turkish and English.
- Regenerated the in-app guides (`ui/guide-content*.js`) and printable bilingual PDF guides (`YazNot-Kullanim-Kilavuzu.pdf`, `YazNot-User-Guide.pdf`).
- Re-rendered both 37-second Turkish and English promo films (`tanitim.mp4`, `tanitim-en.mp4`) to match the updated messaging.
- Updated `docs/DEVELOPMENT.md` and `CONTRIBUTING.md` to reflect the bilingual guide workflow and tracked `vercel/` static deployment.

### Fixed

- Notes now expose the documented right-click / long-press menu (open, rename, share, move, delete). Deleting a note no longer depends on the hover-only × button.
- Confirm dialogs (delete section/group, empty trash, replace-on-restore) are visible again: the overlay gets the `open` class and the card uses the confirm markup the stylesheet expects.
- Toasts use the stylesheet's `kind-*` classes, icon, body and progress bar, so the "Undo" action on a deleted note no longer squeezes the message into the icon column.
- Removed two NUL-filled duplicate copies of the user guide under `crates/yaznot-core/docs/`; the guide source is `docs/USER-GUIDE*.md`.

## [1.0.0] - 2026-11-10

### Added

- Windows desktop application built with Tauri 2 and Rust
- Installable PWA built from the same interface
- Sections, optional groups and rich-text notes
- On-device Turkish/English speech-to-text
- Supabase cloud sync with offline-first local storage
- Multiple accounts with a local session vault
- PDF, TXT and Markdown import/export
- Reading mode, focus mode, dark/light themes and editor width settings
- Trash with 30-day retention, undo and bulk actions
- Daily automatic backups and JSON backup/restore
- In-app user guide and a released PDF version

### Security

- Content Security Policy for the desktop webview
- Path and file-name validation in native commands
- External links restricted to http(s)
- Supabase row-level security documented in `docs/SUPABASE.md`

### Performance

- PDF engine loaded only when needed
- Speech worker released when idle to free model memory
- WebView2 low-memory mode when the window is idle or in the background

### Notes

- The interface is Turkish and English.
- Windows builds are not code-signed yet.
