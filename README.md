# YazNot

**English** · [Türkçe](README.tr.md)

YazNot is a calm, offline-first notebook for **Windows desktop** and **Android/iOS phones and tablets**. Organize your writing into sections and optional groups, capture thoughts with on-device Turkish and English speech-to-text, and keep writing whether you have a connection or not. Every change is saved locally first and synced to your account via Supabase when you are back online.

Built with **Tauri 2**, **Rust (>90% of codebase)**, and **WebAssembly** for a tiny **1.9 MB** Windows desktop installer, the exact same interface ships as an installable **Progressive Web App (PWA)**—serving as YazNot's dedicated mobile & tablet edition without App Store or Play Store developer fees (so a free, non-profit open-source project stays 100% free), while also working in any desktop browser. Both the interface and the built-in user guide are bilingual (Turkish and English).

![The YazNot editor](vercel/app-shot.png)

## Try YazNot

- **Landing page:** [yaznot.vercel.app](https://yaznot.vercel.app/)
- **Mobile (Android/iOS PWA) & Web:** [yaznot.vercel.app/app](https://yaznot.vercel.app/app/) — install directly to your phone or tablet home screen, no app store required
- **Windows installer:** [YazNot-Setup-1.0.0.exe](https://yaznot.vercel.app/YazNot-Setup-1.0.0.exe) (1.9 MB, Windows 10/11 64-bit)
- **User guide (PDF):** [English](https://yaznot.vercel.app/kilavuz-en.pdf) · [Türkçe](https://yaznot.vercel.app/kilavuz.pdf) (also built into the app)
- **Source:** [github.com/cankaracas/YazNot](https://github.com/cankaracas/YazNot)

An account (Google sign-in or one-time email code) is required to sync across devices. The hosted app connects to the Supabase project configured in `vercel/app/config.json`; self-hosted builds connect to whichever Supabase project you configure.

## Why YazNot

- **Instant offline-first startup.** On launch, notes render immediately from local IndexedDB while cloud sync runs in the background; the PWA uses a Stale-While-Revalidate service worker for instant mobile opens.
- **Rust + WebAssembly core & private on-device speech-to-text.** HTML sanitization, Markdown/HTML conversion, search, stats, and trash/backup merges run in `crates/yaznot-core` (compiled into the WASM UI), while audio DSP, mel-fbank, SentencePiece, and CTC/beam search run in `crates/yaznot-stt-core` (WASM) alongside ONNX Runtime Web for the [Duyu-small](https://huggingface.co/KaanAydinli/Duyu-small) int8 model. On desktop, the ONNX Runtime WASM binary is downloaded once with SHA-256 verification alongside the ~56 MB model on first STT use and cached offline—keeping the installer at **1.9 MB**. Your voice never leaves your device.
- **Structured yet distraction-free.** Flat lists or two-level grouped sections, emoji and color accents, list or card layouts, rich text (headings, lists, quotes, links, compressed images), live word count, reading time, `Ctrl+Shift+F` focus mode, and a book-like reader view.
- **Fast search & safe recovery.** `Ctrl+K` searches across every notebook; `Ctrl+F` filters the open section. Bulk select to move, export, or delete, undo immediately from toasts, or restore from the 30-day trash.
- **Portable & yours.** Export notes as PDF, TXT, or Markdown; export whole sections as Markdown; import TXT, Markdown, or text-based PDFs; and create or restore portable JSON backups. Desktop builds also take automatic daily backups (last 7 copies per account).
- **Sharing & multi-account.** Share any section, group, or note by email (`Shares → Incoming`), and keep multiple accounts signed in on the same device with strictly isolated notes and settings.
- **Zero telemetry.** No analytics, no crash-reporting SDKs, no ads, and no tracking.

Windows desktop builds additionally provide native WebView2 PDF export, pure-Rust PDF text import (`lopdf`), direct file saving, and one-click migration from legacy local backups on first launch.

## Architecture

```text
crates/                 >90% pure-Rust workspace
 ├── yaznot-core/       Models, Markdown, HTML sanitizer/converter, Turkish search, stats, guide, PDF extractor
 ├── yaznot-stt-core/   Audio DSP, mel-fbank, NPY/NPZ, SentencePiece, CTC/beam decoder (WASM)
 ├── yaznot-cloud/      Pure-Rust Supabase GoTrue/PostgREST client, IndexedDB, multi-account vault, sync engine
 ├── yaznot-web/        Direct-DOM WebAssembly UI for both Desktop and PWA (zero-clone persistence)
 ├── yaznot-desktop/    Tauri 2 shell, Win32 process-tree RAM trimmer, TrySuspend, EcoQoS, mimalloc, PDF/OAuth
 └── yaznot-cli/        Build, packaging, dev-server, and Linguist/size audit CLI

web/                    PWA shell (index.html, boot.js, style.css, manifest.json, service-worker.js)
vercel/                 Bilingual landing page and deployable static site root (app/ + setup exe + guides)
docs/                   Architecture, privacy, development, Supabase, and bilingual user guides
```

Native capabilities are exposed through a minimal, capability-restricted bridge; when running in a browser, the same UI cleanly falls back to standard Web APIs. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full data model and bridge contract.

## Requirements

- **Node.js 20+**
- **Rust 1.85+** (Rust 2024 edition) with the MSVC toolchain (for desktop builds on Windows)
- **wasm32-unknown-unknown** target and **wasm-bindgen-cli 0.2.100**
  (`rustup target add wasm32-unknown-unknown` and
  `cargo install wasm-bindgen-cli --version 0.2.100`)
- **Visual Studio C++ Build Tools** (on Windows)
- **WebView2** on Windows 10/11 (preinstalled on modern Windows systems)
- A **Supabase project** for authentication and sync

## Getting started

```bash
git clone https://github.com/cankaracas/YazNot.git
cd YazNot
npm ci
cp web/config.example.json web/config.json   # then add your Supabase URL and publishable key
```

Build and run the same Rust/WebAssembly interface in each target:

```bash
npm run build:wasm      # compile the UI and STT crates to WebAssembly
npm run build:pwa       # assemble dist/pwa/
npm run serve           # http://127.0.0.1:8080
npm run build:desktop   # stage dist/desktop/ and build YazNot.exe
```

`npm run build:desktop` writes the Windows binary to the repository root. The
NSIS installer is packaged separately with `npx tauri build` from
`crates/yaznot-desktop/`.

### Supabase setup

1. Create a new Supabase project.
2. Run the SQL schema in [docs/SUPABASE.md](docs/SUPABASE.md) to create `kv_store` and `shares` with row-level security (RLS).
3. Enable your preferred sign-in providers (Email OTP and/or Google OAuth).
4. Add your app URLs under **Authentication → URL Configuration**.

Only the **publishable** (anon) key belongs in `web/config.json`. Never commit `web/config.json`, a `service_role` key, `.env` files, or any other secret.

## Tests

```bash
cargo test --workspace --exclude yaznot-desktop
cargo clippy --workspace --exclude yaznot-desktop --all-targets -- -D warnings
cargo test -p yaznot-desktop
```

The speech-to-text model is exercised by the `yaznot-stt-core` parity tests; the
optional real-model run needs local model and audio files, see
[docs/STT.md](docs/STT.md) for details.

## Deployment

`vercel/` is the static site root and is served without a remote build step.
After changing the UI, rebuild the PWA and mirror it into the tracked deploy
folder:

```bash
npm run build:pwa
# copy dist/pwa/* into vercel/app/ (keep the guide PDFs)
```

```text
vercel/
├── index.html, style.css, site.js   Bilingual landing page
├── app/                             Installable PWA
├── tanitim.mp4, tanitim-en.mp4      Turkish & English promo films
├── kilavuz.pdf, kilavuz-en.pdf      Turkish & English PDF guides
└── YazNot-Setup-<version>.exe       Windows NSIS installer
```

The Vercel project uses `vercel/` as its root directory. Tracked output files ensure a Git push publishes the exact verified build. Remember to add your production domain to Supabase's Redirect URLs.

## Security & privacy

- Cloud data is stored in the configured Supabase project and isolated per user via row-level security (RLS).
- Speech-to-text runs locally on the device; audio is never uploaded.
- No telemetry, analytics, or advertising SDKs are included.
- See [SECURITY.md](SECURITY.md) for vulnerability reporting and [docs/PRIVACY.md](docs/PRIVACY.md) for the complete data flow.

## Documentation

- [Architecture](docs/ARCHITECTURE.md)
- [Development & build](docs/DEVELOPMENT.md)
- [Supabase setup](docs/SUPABASE.md)
- [Privacy](docs/PRIVACY.md)
- [Speech-to-text](docs/STT.md)
- [User guide (English)](docs/USER-GUIDE.md)
- [Kullanım kılavuzu (Türkçe)](docs/USER-GUIDE.tr.md)
- [Roadmap](docs/ROADMAP.md)

## Acknowledgements

On-device speech-to-text uses [Duyu-small](https://huggingface.co/KaanAydinli/Duyu-small), created by **Kaan Aydınlı** and released under the Apache-2.0 licence. The model is downloaded at runtime and executes locally on the user's device. YazNot is an independent project and is not affiliated with or endorsed by the model author.

Thank you to the Tauri, ONNX Runtime, lopdf, and Supabase maintainers, and to everyone who shares open-source code, models, and documentation. See [ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Contributing

Bug reports, feature ideas, and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## Licence

[MIT](LICENSE)
