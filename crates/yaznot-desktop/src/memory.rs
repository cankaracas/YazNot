use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};

static STT_BUSY: AtomicBool = AtomicBool::new(false);
static SUSPENDED: AtomicBool = AtomicBool::new(false);
static SUSPEND_GEN: AtomicU64 = AtomicU64::new(0);

/// WebView2'de bellek tüketen ancak not uygulaması için gerekmeyen tarayıcı
/// özelliklerini (otomatik doldurma, şifre kaydı, durum çubuğu, kaydırma gezinmesi vb.) kapatır.
pub fn configure_webview_settings(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        let _ = window.with_webview(move |webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                ICoreWebView2Settings4, ICoreWebView2Settings5, ICoreWebView2Settings6,
            };
            use windows::core::Interface;

            let controller = webview.controller();
            let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
                return;
            };
            let Ok(settings) = (unsafe { core.Settings() }) else {
                return;
            };
            unsafe {
                let _ = settings.SetIsStatusBarEnabled(false);
                let _ = settings.SetIsBuiltInErrorPageEnabled(false);
                if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                    let _ = s4.SetIsPasswordAutosaveEnabled(false);
                    let _ = s4.SetIsGeneralAutofillEnabled(false);
                }
                if let Ok(s5) = settings.cast::<ICoreWebView2Settings5>() {
                    let _ = s5.SetIsPinchZoomEnabled(false);
                }
                if let Ok(s6) = settings.cast::<ICoreWebView2Settings6>() {
                    let _ = s6.SetIsSwipeNavigationEnabled(false);
                }
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

#[cfg(windows)]
mod win32 {
    use std::collections::{HashMap, HashSet, VecDeque};

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
        ProcessPowerThrottling, SetProcessInformation,
    };

    /// `root_pid` ve altındaki tüm çocuk/torun süreçlerin PID listesini döndürür.
    pub fn collect_process_tree(root_pid: u32) -> Vec<u32> {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
                return vec![root_pid];
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    children
                        .entry(entry.th32ParentProcessID)
                        .or_default()
                        .push(entry.th32ProcessID);
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }

        let mut seen = HashSet::new();
        let mut result = Vec::new();
        let mut queue = VecDeque::new();
        seen.insert(root_pid);
        queue.push_back(root_pid);

        while let Some(pid) = queue.pop_front() {
            result.push(pid);
            if let Some(kids) = children.get(&pid) {
                for &kid in kids {
                    if seen.insert(kid) {
                        queue.push_back(kid);
                    }
                }
            }
        }
        result
    }

    pub fn current_pid() -> u32 {
        unsafe { GetCurrentProcessId() }
    }

    pub fn trim_pid_working_set(pid: u32) {
        unsafe {
            if let Ok(handle) =
                OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, pid)
            {
                let _ = K32EmptyWorkingSet(handle);
                let _ = CloseHandle(handle);
            }
        }
    }

    pub fn set_pid_eco_qos(pid: u32, enable: bool) {
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if enable {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_SET_INFORMATION, false, pid) {
                let _ = SetProcessInformation(
                    handle,
                    ProcessPowerThrottling,
                    (&raw const state).cast(),
                    std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
                );
                let _ = CloseHandle(handle);
            }
        }
    }

    pub fn trim_all_and_eco(eco: bool) {
        let root = current_pid();
        for pid in collect_process_tree(root) {
            trim_pid_working_set(pid);
            if pid != root {
                set_pid_eco_qos(pid, eco);
            }
        }
    }

    pub fn clear_eco_all() {
        let root = current_pid();
        for pid in collect_process_tree(root) {
            if pid != root {
                set_pid_eco_qos(pid, false);
            }
        }
    }

    #[allow(dead_code)]
    fn _handle_type_check(_: HANDLE) {}
}

/// Aktif modda yalnızca yardımcı süreçlerin (`main`, `browser`, `gpu-process`, `NetworkService`,
/// `StorageService`, `crashpad`) çalışma kümesini boşaltır; aktif `renderer` sıcak kalır.
pub fn trim_helpers(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        let _ = window.with_webview(move |webview| {
            use std::collections::HashSet;
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_PROCESS_KIND_RENDERER, ICoreWebView2_2, ICoreWebView2Environment8,
            };
            use windows::core::Interface;

            let root = win32::current_pid();
            let mut renderer_pids: HashSet<u32> = HashSet::new();
            let mut browser_pid: Option<u32> = None;

            if let Ok(core) = unsafe { webview.controller().CoreWebView2() } {
                let mut bpid = 0u32;
                if unsafe { core.BrowserProcessId(&mut bpid) }.is_ok() && bpid != 0 {
                    browser_pid = Some(bpid);
                }
                if let Ok(core2) = core.cast::<ICoreWebView2_2>()
                    && let Ok(env) = unsafe { core2.Environment() }
                    && let Ok(env8) = env.cast::<ICoreWebView2Environment8>()
                    && let Ok(list) = unsafe { env8.GetProcessInfos() }
                {
                    let mut count = 0u32;
                    if unsafe { list.Count(&mut count) }.is_ok() {
                        for i in 0..count {
                            if let Ok(info) = unsafe { list.GetValueAtIndex(i) } {
                                let mut pid = 0i32;
                                let mut kind = Default::default();
                                if unsafe { info.ProcessId(&mut pid) }.is_ok()
                                    && unsafe { info.Kind(&mut kind) }.is_ok()
                                    && kind == COREWEBVIEW2_PROCESS_KIND_RENDERER
                                    && pid > 0
                                {
                                    renderer_pids.insert(pid as u32);
                                }
                            }
                        }
                    }
                }
            }

            if renderer_pids.is_empty() {
                win32::trim_pid_working_set(root);
                if let Some(bpid) = browser_pid {
                    win32::trim_pid_working_set(bpid);
                }
                return;
            }

            for pid in win32::collect_process_tree(root) {
                if !renderer_pids.contains(&pid) {
                    win32::trim_pid_working_set(pid);
                }
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

/// WebView2'nin bellek hedef seviyesini değiştirir ve `low = true` iken
/// tüm süreç ağacının çalışma kümesini boşaltıp EcoQoS uygular.
pub fn apply(window: &WebviewWindow, low: bool) {
    if low && STT_BUSY.load(Ordering::Relaxed) {
        return;
    }

    #[cfg(windows)]
    {
        let _ = window.with_webview(move |webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_3, ICoreWebView2_19,
            };
            use windows::core::Interface;

            let controller = webview.controller();
            if let Ok(core) = unsafe { controller.CoreWebView2() } {
                if !low && SUSPENDED.swap(false, Ordering::SeqCst) {
                    SUSPEND_GEN.fetch_add(1, Ordering::SeqCst);
                    if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                        unsafe {
                            let _ = core3.Resume();
                        }
                    }
                    unsafe {
                        let _ = controller.SetIsVisible(true);
                    }
                }
                if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                    let level = if low {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                    } else {
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                    };
                    unsafe {
                        let _ = core19.SetMemoryUsageTargetLevel(level);
                    }
                }
            }

            if low {
                win32::trim_all_and_eco(true);
            } else {
                win32::clear_eco_all();
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = (window, low);
    }
}

/// Pencere simge durumuna küçültüldüğünde (STT meşgul değilse) WebView2'yi askıya alır.
pub fn enter_suspended(window: &WebviewWindow) {
    if STT_BUSY.load(Ordering::Relaxed) || SUSPENDED.swap(true, Ordering::SeqCst) {
        return;
    }
    let suspend_gen = SUSPEND_GEN.fetch_add(1, Ordering::SeqCst).wrapping_add(1);

    #[cfg(windows)]
    {
        let _ = window.with_webview(move |webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, ICoreWebView2_3, ICoreWebView2_19,
            };
            use webview2_com::TrySuspendCompletedHandler;
            use windows::core::Interface;

            if !SUSPENDED.load(Ordering::SeqCst)
                || SUSPEND_GEN.load(Ordering::SeqCst) != suspend_gen
            {
                return;
            }

            let controller = webview.controller();
            let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
                SUSPENDED.store(false, Ordering::SeqCst);
                return;
            };
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                unsafe {
                    let _ = core19.SetMemoryUsageTargetLevel(
                        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                    );
                }
            }
            unsafe {
                let _ = controller.SetIsVisible(false);
            }
            if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(move |_err, _succeeded| {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(150));
                        if SUSPENDED.load(Ordering::SeqCst)
                            && SUSPEND_GEN.load(Ordering::SeqCst) == suspend_gen
                        {
                            win32::trim_all_and_eco(true);
                        }
                    });
                    Ok(())
                }));
                if unsafe { core3.TrySuspend(&handler) }.is_err()
                    && SUSPENDED.load(Ordering::SeqCst)
                    && SUSPEND_GEN.load(Ordering::SeqCst) == suspend_gen
                {
                    win32::trim_all_and_eco(true);
                }
            } else if SUSPENDED.load(Ordering::SeqCst)
                && SUSPEND_GEN.load(Ordering::SeqCst) == suspend_gen
            {
                win32::trim_all_and_eco(true);
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = (window, suspend_gen);
    }
}

/// Pencere geri açıldığında veya odaklandığında askıdan çıkarır.
pub fn resume_from_suspend(window: &WebviewWindow) {
    SUSPEND_GEN.fetch_add(1, Ordering::SeqCst);
    #[cfg(windows)]
    {
        win32::clear_eco_all();
    }
    if !SUSPENDED.swap(false, Ordering::SeqCst) {
        return;
    }

    #[cfg(windows)]
    {
        let _ = window.with_webview(move |webview| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_3, ICoreWebView2_19,
            };
            use windows::core::Interface;

            let controller = webview.controller();
            if let Ok(core) = unsafe { controller.CoreWebView2() } {
                if let Ok(core3) = core.cast::<ICoreWebView2_3>() {
                    unsafe {
                        let _ = core3.Resume();
                    }
                }
                if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                    unsafe {
                        let _ = core19.SetMemoryUsageTargetLevel(
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
                        );
                    }
                }
            }
            unsafe {
                let _ = controller.SetIsVisible(true);
            }
        });
    }

    #[cfg(not(windows))]
    {
        let _ = window;
    }
}

pub fn on_window_blur(window: &WebviewWindow) {
    let _ = (window.is_minimized().unwrap_or(false), STT_BUSY.load(Ordering::Relaxed));
    // Ön yüz 3 sn odak kaybı zamanlayıcısını yönetir; burada erken dondurma yapılmaz.
}

/// Geçici PDF / OAuth pencereleri kapandıktan sonra ana yardımcı süreçleri temizler.
pub fn schedule_post_child_trim(app: &AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        if let Some(main_win) = handle.get_webview_window("main") {
            trim_helpers(&main_win);
        }
    });
}

#[tauri::command]
pub fn set_memory_level(window: WebviewWindow, low: bool) {
    if crate::commands::require_main(&window).is_err() {
        return;
    }
    apply(&window, low);
}

#[tauri::command]
pub fn trim_helper_processes(window: WebviewWindow) {
    if crate::commands::require_main(&window).is_err() {
        return;
    }
    trim_helpers(&window);
}

#[tauri::command]
pub fn set_stt_busy(window: WebviewWindow, busy: bool) {
    if crate::commands::require_main(&window).is_err() {
        return;
    }
    STT_BUSY.store(busy, Ordering::SeqCst);
    if busy {
        resume_from_suspend(&window);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::win32::{collect_process_tree, current_pid};

    #[test]
    fn collect_process_tree_includes_current_process() {
        let pid = current_pid();
        let tree = collect_process_tree(pid);
        assert!(!tree.is_empty());
        assert!(tree.contains(&pid));
    }
}
