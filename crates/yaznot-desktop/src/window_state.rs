use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::paths;

const SAVE_INTERVAL: Duration = Duration::from_millis(400);
const MIN_WIDTH: f64 = 900.0;
const MIN_HEIGHT: f64 = 600.0;
pub const LOW_RAM_BROWSER_ARGS: &str = concat!(
    "--renderer-process-limit=1 ",
    "--process-per-site ",
    "--disable-extensions ",
    "--disable-sync ",
    "--disable-background-networking ",
    "--disable-component-update ",
    "--disable-default-apps ",
    "--no-pings ",
    "--disable-breakpad ",
    "--disable-crash-reporter ",
    "--disable-features=msSmartScreenProtection,Translate,OptimizationHints,MediaRouter,BackForwardCache,SpareRendererForSitePerProcess,CalculateNativeWinOcclusion ",
    "--js-flags=\"--expose-gc --optimize-for-size --wasm-lazy-compilation\""
);

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct WindowState {
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub width: i32,
    pub height: i32,
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            x: None,
            y: None,
            width: 1200,
            height: 800,
            maximized: false,
        }
    }
}

/// Kaydedilen pencere konumunun bağlı ekranlardan en az biriyle anlamlı ölçüde
/// kesişip kesişmediğini denetler (çıkarılmış ikinci monitörde ekran dışı açılmayı önler).
fn is_position_visible(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    monitors: &[(i32, i32, i32, i32)],
) -> bool {
    if monitors.is_empty() {
        return true;
    }
    let win_right = x.saturating_add(width);
    let win_bottom = y.saturating_add(height);
    monitors.iter().any(|&(mx, my, mw, mh)| {
        let mon_right = mx.saturating_add(mw);
        let mon_bottom = my.saturating_add(mh);
        let overlap_x = win_right.min(mon_right) - x.max(mx);
        let overlap_y = win_bottom.min(mon_bottom) - y.max(my);
        // Başlık çubuğu ulaşılabilir olmalı (üst kenar ekranın çok üstünde kalmamalı).
        overlap_x >= 100 && overlap_y >= 60 && y >= my.saturating_sub(24) && y < mon_bottom - 40
    })
}

pub fn create_main_window(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let state = load(app);

    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("YazNot")
        .inner_size(state.width as f64, state.height as f64)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true)
        .disable_drag_drop_handler()
        .additional_browser_args(LOW_RAM_BROWSER_ARGS);

    if let (Some(x), Some(y)) = (state.x, state.y) {
        let monitors: Vec<(i32, i32, i32, i32)> = app
            .available_monitors()
            .unwrap_or_default()
            .into_iter()
            .map(|m| {
                let scale = m.scale_factor().max(0.1);
                let pos = m.position();
                let size = m.size();
                (
                    (pos.x as f64 / scale).round() as i32,
                    (pos.y as f64 / scale).round() as i32,
                    (size.width as f64 / scale).round() as i32,
                    (size.height as f64 / scale).round() as i32,
                )
            })
            .collect();
        if is_position_visible(x, y, state.width, state.height, &monitors) {
            builder = builder.position(x as f64, y as f64);
        }
    }

    let window = builder.build()?;
    crate::memory::configure_webview_settings(&window);
    if state.maximized {
        let _ = window.maximize();
    }

    let handle = app.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { .. } => save_now(&handle),
        WindowEvent::Resized(_) => {
            if let Some(win) = handle.get_webview_window("main") {
                if win.is_minimized().unwrap_or(false) {
                    crate::memory::enter_suspended(&win);
                } else {
                    crate::memory::resume_from_suspend(&win);
                }
            }
            schedule_save(&handle);
        }
        WindowEvent::Moved(_) => schedule_save(&handle),
        WindowEvent::Focused(true) => {
            if let Some(win) = handle.get_webview_window("main") {
                crate::memory::resume_from_suspend(&win);
            }
        }
        WindowEvent::Focused(false) => {
            if let Some(win) = handle.get_webview_window("main") {
                crate::memory::on_window_blur(&win);
            }
        }
        _ => {}
    });

    Ok(())
}

fn state_path(app: &AppHandle) -> std::path::PathBuf {
    paths::root(app).join("window-state.json")
}

fn load(app: &AppHandle) -> WindowState {
    let Ok(raw) = std::fs::read_to_string(state_path(app)) else {
        return WindowState::default();
    };
    let Ok(mut state) = serde_json::from_str::<WindowState>(&raw) else {
        return WindowState::default();
    };
    if state.width < MIN_WIDTH as i32 {
        state.width = WindowState::default().width;
    }
    if state.height < MIN_HEIGHT as i32 {
        state.height = WindowState::default().height;
    }
    state
}

fn schedule_save(app: &AppHandle) {
    static DEADLINE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    let lock = DEADLINE.get_or_init(|| Mutex::new(None));
    let mut deadline = lock.lock().unwrap_or_else(|e| e.into_inner());
    let should_spawn = deadline.is_none();
    *deadline = Some(Instant::now() + SAVE_INTERVAL);
    drop(deadline);

    if !should_spawn {
        return;
    }

    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            let wait = {
                let mut deadline = lock.lock().unwrap_or_else(|e| e.into_inner());
                let Some(target) = *deadline else {
                    return;
                };
                let now = Instant::now();
                if now >= target {
                    *deadline = None;
                    break;
                }
                target.duration_since(now)
            };
            std::thread::sleep(wait);
        }
        save_now(&handle);
    });
}

fn save_now(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_minimized().unwrap_or(false) {
        return;
    }

    let scale = window.scale_factor().unwrap_or(1.0);
    let maximized = window.is_maximized().unwrap_or(false);
    let mut state = load(app);

    if !maximized {
        if let Ok(size) = window.inner_size() {
            state.width = (size.width as f64 / scale).round() as i32;
            state.height = (size.height as f64 / scale).round() as i32;
        }
        if let Ok(position) = window.outer_position() {
            state.x = Some((position.x as f64 / scale).round() as i32);
            state.y = Some((position.y as f64 / scale).round() as i32);
        }
    }
    state.maximized = maximized;

    if let Ok(body) = serde_json::to_string(&state) {
        let _ = paths::write_atomic(&state_path(app), body.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::is_position_visible;

    #[test]
    fn accepts_window_inside_primary_or_secondary_monitor() {
        let monitors = [(0, 0, 1920, 1080), (1920, 0, 1920, 1080)];
        assert!(is_position_visible(100, 100, 1200, 800, &monitors));
        assert!(is_position_visible(2100, 80, 1200, 800, &monitors));
    }

    #[test]
    fn rejects_window_stranded_on_unplugged_monitor() {
        let monitors = [(0, 0, 1920, 1080)];
        assert!(!is_position_visible(2100, 80, 1200, 800, &monitors));
        assert!(!is_position_visible(-2000, 100, 1200, 800, &monitors));
        assert!(!is_position_visible(100, -500, 1200, 800, &monitors));
        assert!(!is_position_visible(100, 1200, 1200, 800, &monitors));
    }
}
