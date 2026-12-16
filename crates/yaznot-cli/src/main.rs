//! YazNot build, packaging, dev-server, and Linguist/size audit CLI.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::thread;

use clap::{Parser, Subcommand};
use flate2::Compression;
use flate2::write::GzEncoder;
use sha1::{Digest, Sha1};

#[derive(Parser)]
#[command(name = "yaznot-cli", about = "Build, serve, and audit YazNot")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compile yaznot-web and yaznot-stt-core to wasm32 and run wasm-bindgen (+ wasm-opt if available).
    BuildWasm,
    /// Assemble dist/pwa/ from web/ with SHA-1 cache-busted service worker.
    BuildPwa,
    /// Build dist/pwa/ and sync it cleanly into vercel/app/ for deployment.
    BuildVercel,
    /// Stage dist/desktop/, build yaznot-desktop --release, and copy YazNot.exe to repo root.
    BuildDesktop,
    /// Serve dist/pwa/ over HTTP using stdlib TcpListener.
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
    /// Print GitHub Linguist byte percentages, line counts, and raw/gzipped artifact sizes.
    Audit,
}

fn main() {
    let cli = Cli::parse();
    let res = match cli.cmd {
        Cmd::BuildWasm => cmd_build_wasm(),
        Cmd::BuildPwa => cmd_build_pwa(),
        Cmd::BuildVercel => cmd_build_vercel(),
        Cmd::BuildDesktop => cmd_build_desktop(),
        Cmd::Serve { host, port } => cmd_serve(&host, port),
        Cmd::Audit => cmd_audit(),
    };
    if let Err(e) = res {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn find_root() -> Result<PathBuf, String> {
    let mut dir = std::env::current_dir().map_err(|e| format!("cwd: {e}"))?;
    loop {
        if dir.join("Cargo.toml").is_file() && dir.join("web").is_dir() {
            return Ok(dir);
        }
        if !dir.pop() {
            break;
        }
    }
    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(Path::to_path_buf);
    if let Some(root) = fallback
        && root.join("Cargo.toml").is_file()
        && root.join("web").is_dir()
    {
        return Ok(root);
    }
    Err("could not locate workspace root containing Cargo.toml and web/".into())
}

fn run_step(prog: &str, args: &[&str], cwd: &Path) -> Result<(), String> {
    let status = Command::new(prog)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("failed to spawn {prog}: {e}"))?;
    if !status.success() {
        return Err(format!("{prog} {} exited with {status}", args.join(" ")));
    }
    Ok(())
}

fn cmd_build_wasm() -> Result<(), String> {
    let root = find_root()?;
    run_step(
        "cargo",
        &[
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "yaznot-web",
        ],
        &root,
    )?;
    run_step(
        "cargo",
        &[
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "yaznot-stt-core",
            "--features",
            "wasm",
        ],
        &root,
    )?;
    for stale in [
        "web/pkg/yaznot_app.d.ts",
        "web/pkg/yaznot_app_bg.wasm.d.ts",
        "web/stt/duyu_core_wasm.d.ts",
        "web/stt/duyu_core_wasm_bg.wasm.d.ts",
    ] {
        let p = root.join(stale);
        if p.is_file() {
            let _ = fs::remove_file(p);
        }
    }
    run_step(
        "wasm-bindgen",
        &[
            "--no-typescript",
            "--target",
            "no-modules",
            "--no-modules-global",
            "yaznotAppWasm",
            "--out-dir",
            "web/pkg",
            "--out-name",
            "yaznot_app",
            "target/wasm32-unknown-unknown/release/yaznot_web.wasm",
        ],
        &root,
    )?;
    run_step(
        "wasm-bindgen",
        &[
            "--no-typescript",
            "--target",
            "no-modules",
            "--no-modules-global",
            "duyuCoreWasm",
            "--out-dir",
            "web/stt",
            "--out-name",
            "duyu_core_wasm",
            "target/wasm32-unknown-unknown/release/yaznot_stt_core.wasm",
        ],
        &root,
    )?;

    if Command::new("wasm-opt").arg("--version").output().is_ok() {
        for rel in [
            "web/pkg/yaznot_app_bg.wasm",
            "web/stt/duyu_core_wasm_bg.wasm",
        ] {
            if root.join(rel).is_file() {
                run_step("wasm-opt", &["-Oz", "-o", rel, rel], &root)?;
            }
        }
    }
    Ok(())
}

fn reset_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        fs::remove_dir_all(dir).map_err(|e| format!("remove {}: {e}", dir.display()))?;
    }
    fs::create_dir_all(dir).map_err(|e| format!("mkdir {}: {e}", dir.display()))
}

fn copy_filtered(
    src_root: &Path,
    cur: &Path,
    dst_root: &Path,
    exclude: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let entries = fs::read_dir(cur).map_err(|e| format!("read_dir {}: {e}", cur.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        let rel = path
            .strip_prefix(src_root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if exclude(&rel) {
            continue;
        }
        let target = dst_root.join(&rel);
        if path.is_dir() {
            fs::create_dir_all(&target).map_err(|e| format!("mkdir {}: {e}", target.display()))?;
            copy_filtered(src_root, &path, dst_root, exclude)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
            }
            fs::copy(&path, &target)
                .map_err(|e| format!("copy {} -> {}: {e}", path.display(), target.display()))?;
        }
    }
    Ok(())
}

fn collect_files(cur: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(cur).map_err(|e| format!("read_dir {}: {e}", cur.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    out.sort();
    Ok(())
}

fn compute_dir_sha1_8(dir: &Path, skip_rel: &str) -> Result<String, String> {
    let mut files = Vec::new();
    collect_files(dir, &mut files)?;
    let mut hasher = Sha1::new();
    for path in files {
        let rel = path
            .strip_prefix(dir)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if rel == skip_rel {
            continue;
        }
        hasher.update(rel.as_bytes());
        let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
        hasher.update(&bytes);
    }
    let digest = hasher.finalize();
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}",
        digest[0], digest[1], digest[2], digest[3]
    ))
}

fn patch_service_worker(sw_src: &str, hash8: &str) -> Result<String, String> {
    if !sw_src.contains("yaznot-dev") {
        return Err(
            "service-worker.js is missing the 'yaznot-dev' cache key placeholder".to_string(),
        );
    }
    Ok(sw_src.replacen("yaznot-dev", &format!("yaznot-{hash8}"), 1))
}

fn is_pwa_excluded(rel: &str) -> bool {
    rel == "print.html"
        || rel == "config.example.json"
        || rel == "service-worker.js"
        || rel == "logo-mark-256.png"
        || rel == "assets"
        || rel.starts_with("assets/")
}

fn is_desktop_excluded(rel: &str) -> bool {
    rel == "service-worker.js"
        || rel == "manifest.json"
        || rel == "config.example.json"
        || rel == "stt/ort-wasm-simd-threaded.wasm"
        || rel == "logo-mark-256.png"
        || rel == "icon-192.png"
        || rel == "icon-512.png"
        || rel == "icon-maskable-192.png"
        || rel == "icon-maskable-512.png"
        || rel == "apple-touch-icon.png"
        || rel == "favicon-32.png"
        || rel == "assets"
        || rel.starts_with("assets/")
}

fn write_patched_sw(web: &Path, dst: &Path) -> Result<String, String> {
    let hash8 = compute_dir_sha1_8(dst, "service-worker.js")?;
    let sw = fs::read_to_string(web.join("service-worker.js"))
        .map_err(|e| format!("service-worker.js: {e}"))?;
    let patched = patch_service_worker(&sw, &hash8)?;
    fs::write(dst.join("service-worker.js"), patched)
        .map_err(|e| format!("write service-worker.js: {e}"))?;
    Ok(hash8)
}

fn cmd_build_pwa() -> Result<(), String> {
    let root = find_root()?;
    let web = root.join("web");
    let dst = root.join("dist").join("pwa");
    reset_dir(&dst)?;

    copy_filtered(&web, &web, &dst, &is_pwa_excluded)?;

    let hash8 = write_patched_sw(&web, &dst)?;
    println!("Built dist/pwa/ (cache key yaznot-{hash8})");
    Ok(())
}

fn cmd_build_vercel() -> Result<(), String> {
    let root = find_root()?;
    let web = root.join("web");
    let dist_pwa = root.join("dist").join("pwa");
    let vercel_app = root.join("vercel").join("app");

    // Preserve vercel/app/config.json if web/config.json is absent (e.g. fresh git clone).
    let saved_config = fs::read(vercel_app.join("config.json")).ok();

    cmd_build_pwa()?;

    if !dist_pwa.join("config.json").is_file()
        && let Some(cfg_bytes) = saved_config
    {
        fs::write(dist_pwa.join("config.json"), cfg_bytes)
            .map_err(|e| format!("restore dist/pwa/config.json: {e}"))?;
        let hash8 = write_patched_sw(&web, &dist_pwa)?;
        println!("Updated dist/pwa/ with preserved config.json (cache key yaznot-{hash8})");
    }

    reset_dir(&vercel_app)?;
    copy_filtered(&dist_pwa, &dist_pwa, &vercel_app, &|rel| {
        rel == "config.example.json"
    })?;
    println!("Synced vercel/app/ from dist/pwa/");
    Ok(())
}

fn cmd_build_desktop() -> Result<(), String> {
    let root = find_root()?;
    let web = root.join("web");
    let dst = root.join("dist").join("desktop");
    reset_dir(&dst)?;

    copy_filtered(&web, &web, &dst, &is_desktop_excluded)?;

    // Masaüstü için lopdf'siz yalın WASM derlemesi (web/pkg PWA derlemesini bozmadan dist/desktop/pkg üzerine yazar).
    run_step(
        "cargo",
        &[
            "build",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "-p",
            "yaznot-web",
            "--no-default-features",
        ],
        &root,
    )?;
    run_step(
        "wasm-bindgen",
        &[
            "--no-typescript",
            "--target",
            "no-modules",
            "--no-modules-global",
            "yaznotAppWasm",
            "--out-dir",
            "dist/desktop/pkg",
            "--out-name",
            "yaznot_app",
            "target/wasm32-unknown-unknown/release/yaznot_web.wasm",
        ],
        &root,
    )?;
    if Command::new("wasm-opt").arg("--version").output().is_ok() {
        let wasm_path = "dist/desktop/pkg/yaznot_app_bg.wasm";
        if root.join(wasm_path).is_file() {
            run_step("wasm-opt", &["-Oz", "-o", wasm_path, wasm_path], &root)?;
        }
    }

    run_step(
        "cargo",
        &["build", "-p", "yaznot-desktop", "--release"],
        &root,
    )?;

    let bin_name = if cfg!(windows) {
        "yaznot-desktop.exe"
    } else {
        "yaznot-desktop"
    };
    let built = root.join("target").join("release").join(bin_name);
    if built.is_file() {
        let out_name = if cfg!(windows) {
            "YazNot.exe"
        } else {
            "YazNot"
        };
        fs::copy(&built, root.join(out_name))
            .map_err(|e| format!("copy {} -> {out_name}: {e}", built.display()))?;
        println!("Built {out_name}");
    }
    Ok(())
}

fn mime_type(path: &Path) -> &'static str {
    if path.file_name().and_then(|n| n.to_str()) == Some("manifest.json") {
        return "application/manifest+json; charset=utf-8";
    }
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "wasm" => "application/wasm",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "webmanifest" => "application/manifest+json; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn resolve_safe_path(base: &Path, req_path: &str) -> Option<PathBuf> {
    let clean = req_path.split('?').next().unwrap_or("/");
    let rel = clean.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let candidate = Path::new(rel);
    for comp in candidate.components() {
        if !matches!(comp, Component::Normal(_)) {
            return None;
        }
    }
    let full = base.join(candidate);
    if full.is_dir() {
        Some(full.join("index.html"))
    } else {
        Some(full)
    }
}

fn handle_client(mut stream: TcpStream, base: &Path) {
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_path = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = stream.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n");
        return;
    }

    let Some(file_path) = resolve_safe_path(base, raw_path) else {
        let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
        return;
    };
    let Ok(body) = fs::read(&file_path) else {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return;
    };

    let mime = mime_type(&file_path);
    let sw_header = if file_path.file_name().and_then(|n| n.to_str()) == Some("service-worker.js") {
        "Service-Worker-Allowed: /\r\n"
    } else {
        ""
    };
    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n{sw_header}Cache-Control: no-cache\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if method == "GET" {
        let _ = stream.write_all(&body);
    }
}

fn cmd_serve(host: &str, port: u16) -> Result<(), String> {
    let root = find_root()?;
    let base = root.join("dist").join("pwa");
    if !base.is_dir() {
        return Err("dist/pwa/ not found; run `yaznot-cli build-pwa` first".into());
    }
    let addr = format!("{host}:{port}");
    let listener = TcpListener::bind(&addr).map_err(|e| format!("bind {addr}: {e}"))?;
    println!("Serving {} at http://{addr}/", base.display());
    for stream in listener.incoming().flatten() {
        let base = base.clone();
        thread::spawn(move || handle_client(stream, &base));
    }
    Ok(())
}

fn is_audit_excluded(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    if parts
        .first()
        .is_some_and(|p| matches!(*p, "target" | "dist" | ".git" | "node_modules"))
    {
        return true;
    }
    if rel == "vercel" || rel.starts_with("vercel/") {
        return true;
    }
    if rel == "web/pkg" || rel.starts_with("web/pkg/") {
        return true;
    }
    if rel.starts_with("web/stt/ort") || rel.starts_with("web/stt/duyu_core_wasm") {
        return true;
    }
    false
}

fn linguist_lang(path: &Path) -> Option<&'static str> {
    match path.extension().and_then(|e| e.to_str())? {
        "rs" => Some("Rust"),
        "css" => Some("CSS"),
        "js" | "mjs" => Some("JavaScript"),
        "html" | "htm" => Some("HTML"),
        _ => None,
    }
}

fn walk_audit(
    root: &Path,
    cur: &Path,
    stats: &mut BTreeMap<&'static str, (u64, usize)>,
) -> Result<(), String> {
    let entries = fs::read_dir(cur).map_err(|e| format!("read_dir {}: {e}", cur.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("dir entry: {e}"))?;
        let path = entry.path();
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        if is_audit_excluded(&rel) {
            continue;
        }
        if path.is_dir() {
            walk_audit(root, &path, stats)?;
        } else if let Some(lang) = linguist_lang(&path) {
            let bytes = fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
            let lines = bytes.iter().filter(|&&b| b == b'\n').count()
                + usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"));
            let entry = stats.entry(lang).or_insert((0, 0));
            entry.0 += bytes.len() as u64;
            entry.1 += lines;
        }
    }
    Ok(())
}

fn gzip_len(bytes: &[u8]) -> Result<u64, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    enc.write_all(bytes).map_err(|e| format!("gzip: {e}"))?;
    let out = enc.finish().map_err(|e| format!("gzip finish: {e}"))?;
    Ok(out.len() as u64)
}

fn dir_or_file_sizes(path: &Path) -> Result<Option<(u64, u64)>, String> {
    if !path.exists() {
        return Ok(None);
    }
    if path.is_file() {
        let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        return Ok(Some((bytes.len() as u64, gzip_len(&bytes)?)));
    }
    let mut files = Vec::new();
    collect_files(path, &mut files)?;
    let (mut raw, mut gz) = (0u64, 0u64);
    for f in files {
        let bytes = fs::read(&f).map_err(|e| format!("read {}: {e}", f.display()))?;
        raw += bytes.len() as u64;
        gz += gzip_len(&bytes)?;
    }
    Ok(Some((raw, gz)))
}

fn cmd_audit() -> Result<(), String> {
    let root = find_root()?;
    let mut stats: BTreeMap<&'static str, (u64, usize)> = BTreeMap::new();
    walk_audit(&root, &root, &mut stats)?;
    let total_bytes: u64 = stats.values().map(|(b, _)| *b).sum();

    println!("=== GitHub Linguist Source Audit ===");
    let mut rows: Vec<_> = stats.into_iter().collect();
    rows.sort_by_key(|a| std::cmp::Reverse(a.1.0));
    for (lang, (bytes, lines)) in rows {
        let pct = if total_bytes > 0 {
            (bytes as f64 / total_bytes as f64) * 100.0
        } else {
            0.0
        };
        println!("{lang:<12} {pct:6.2}%  ({bytes:>8} B, {lines:>5} lines)");
    }

    println!("\n=== Artifact Sizes (raw / gzipped) ===");
    for (label, p) in [
        ("dist/desktop", root.join("dist").join("desktop")),
        ("dist/pwa", root.join("dist").join("pwa")),
        ("YazNot.exe", root.join("YazNot.exe")),
    ] {
        match dir_or_file_sizes(&p)? {
            Some((raw, gz)) => println!("{label:<16} {raw:>10} B raw / {gz:>10} B gz"),
            None => println!("{label:<16} (not built)"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mime_types_cover_pwa_assets() {
        assert_eq!(mime_type(Path::new("app.wasm")), "application/wasm");
        assert_eq!(
            mime_type(Path::new("ort-wasm-simd-threaded.mjs")),
            "application/javascript; charset=utf-8"
        );
        assert_eq!(mime_type(Path::new("style.css")), "text/css; charset=utf-8");
        assert_eq!(
            mime_type(Path::new("manifest.json")),
            "application/manifest+json; charset=utf-8"
        );
        assert_eq!(
            mime_type(Path::new("index.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(mime_type(Path::new("icon-192.png")), "image/png");
    }

    #[test]
    fn audit_exclusions_match_spec() {
        assert!(is_audit_excluded("target/release/yaznot.exe"));
        assert!(is_audit_excluded("dist/pwa/index.html"));
        assert!(is_audit_excluded("web/pkg/yaznot_app.js"));
        assert!(is_audit_excluded("web/stt/ort.wasm.min.js"));
        assert!(is_audit_excluded("web/stt/duyu_core_wasm.js"));
        assert!(!is_audit_excluded("web/stt/stt-worker.js"));
        assert!(!is_audit_excluded("web/style.css"));
        assert!(!is_audit_excluded("crates/yaznot-cli/src/main.rs"));
    }

    #[test]
    fn safe_path_rejects_traversal() {
        let base = Path::new("/tmp/pwa");
        assert_eq!(resolve_safe_path(base, "/"), Some(base.join("index.html")));
        assert_eq!(
            resolve_safe_path(base, "/style.css?v=1"),
            Some(base.join("style.css"))
        );
        assert_eq!(resolve_safe_path(base, "/../Cargo.toml"), None);
    }

    #[test]
    fn service_worker_patch_replaces_dev_cache_name() {
        let real_sw = include_str!("../../../web/service-worker.js");
        let out = patch_service_worker(real_sw, "a1b2c3d4").expect("real SW must patch");
        assert!(out.contains("var CACHE_NAME = 'yaznot-a1b2c3d4';"));
        assert!(!out.contains("'yaznot-dev'"));
    }

    #[test]
    fn service_worker_patch_fails_without_placeholder() {
        let err = patch_service_worker("var CACHE_NAME = 'yaznot-app-v1';", "a1b2c3d4");
        assert!(err.is_err());
    }

    #[test]
    fn build_exclusions_strip_examples_and_pwa_only_icons() {
        assert!(is_pwa_excluded("config.example.json"));
        assert!(is_pwa_excluded("print.html"));
        assert!(is_pwa_excluded("logo-mark-256.png"));
        assert!(!is_pwa_excluded("icon-maskable-192.png"));
        assert!(is_desktop_excluded("config.example.json"));
        assert!(is_desktop_excluded("icon-192.png"));
        assert!(is_desktop_excluded("icon-maskable-192.png"));
        assert!(is_desktop_excluded("stt/ort-wasm-simd-threaded.wasm"));
        assert!(!is_desktop_excluded("print.html"));
        assert!(!is_desktop_excluded("logo-mark.png"));
    }

    #[test]
    fn gzip_len_compresses_data() {
        let data = vec![b'a'; 1024];
        let gz = gzip_len(&data).unwrap();
        assert!(gz < 64);
    }
}
