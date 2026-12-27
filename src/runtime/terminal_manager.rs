//! `MetaTrader` 5 Terminal Process Lifecycle Manager.
//!
//! Provides discovery of broker MT5 executables, non-intrusive minimized launch,
//! running process detection, and safe graceful termination via `WM_CLOSE` with
//! timeout fallback.

use crate::config::BrokerConfig;
use crate::core::types::BrokerId;
use crate::deploy::discovery::{read_origin, DiscoveredTerminal};
use crate::ui::settings::Mt5DisplayMonitor;
use crossbeam_channel::{bounded, Receiver, Sender};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalLaunchMode {
    Normal,
    Minimized,
    Maximized,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalProcessStatus {
    Running { pid: u32 },
    Stopped,
    NotFound,
}

impl TerminalProcessStatus {
    #[must_use]
    pub const fn is_running(&self) -> bool {
        matches!(self, Self::Running { .. })
    }

    #[must_use]
    pub const fn pid(&self) -> Option<u32> {
        match self {
            Self::Running { pid } => Some(*pid),
            _ => None,
        }
    }
}

struct BgPollWorker {
    req_tx: Option<Sender<()>>,
    res_rx: Receiver<HashMap<PathBuf, u32>>,
    in_flight: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl BgPollWorker {
    fn spawn() -> Option<Self> {
        let (req_tx, req_rx) = bounded::<()>(1);
        let (res_tx, res_rx) = bounded::<HashMap<PathBuf, u32>>(1);
        let in_flight = Arc::new(AtomicBool::new(false));
        let in_flight_worker = Arc::clone(&in_flight);

        let handle = std::thread::Builder::new()
            .name("mt5-proc-poll".to_string())
            .spawn(move || {
                while req_rx.recv().is_ok() {
                    let running = query_running_terminals();
                    let _ = res_tx.try_send(running);
                    in_flight_worker.store(false, Ordering::Release);
                }
            })
            .ok()?;

        Some(Self {
            req_tx: Some(req_tx),
            res_rx,
            in_flight,
            handle: Some(handle),
        })
    }

    fn try_trigger(&self) -> bool {
        if self
            .in_flight
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        if let Some(tx) = &self.req_tx {
            if tx.try_send(()).is_ok() {
                return true;
            }
        }
        self.in_flight.store(false, Ordering::Release);
        false
    }
}

impl Drop for BgPollWorker {
    fn drop(&mut self) {
        self.req_tx.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn discovered_fingerprint(discovered: &[DiscoveredTerminal]) -> u64 {
    let mut hasher = DefaultHasher::new();
    discovered.len().hash(&mut hasher);
    for term in discovered {
        term.friendly_name.hash(&mut hasher);
        term.terminal_dir.hash(&mut hasher);
    }
    hasher.finish()
}

pub struct TerminalManager {
    broker_terminals: HashMap<BrokerId, Option<PathBuf>>,
    canonical_terminals: HashMap<BrokerId, Option<PathBuf>>,
    resolved_signatures: HashMap<BrokerId, (Option<String>, u64)>,
    status_cache: HashMap<BrokerId, TerminalProcessStatus>,
    last_scan: Option<Instant>,
    scan_interval: Duration,
    bg_worker: Option<BgPollWorker>,
}

impl Default for TerminalManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TerminalManager {
    #[must_use]
    pub fn new() -> Self {
        Self {
            broker_terminals: HashMap::new(),
            canonical_terminals: HashMap::new(),
            resolved_signatures: HashMap::new(),
            status_cache: HashMap::new(),
            last_scan: None,
            scan_interval: Duration::from_millis(1000),
            bg_worker: None,
        }
    }

    /// Resolve the MT5 executable path for a specific broker.
    #[must_use]
    pub fn resolve_terminal_path(
        broker: &BrokerConfig,
        discovered: &[DiscoveredTerminal],
    ) -> Option<PathBuf> {
        // 1. Explicit override from broker config
        if let Some(custom) = &broker.terminal_path {
            let p = PathBuf::from(custom);
            if p.is_file() {
                return Some(p);
            }
            if p.is_dir() {
                for exe in ["terminal64.exe", "terminal.exe"] {
                    let candidate = p.join(exe);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }

        // 2. Scan discovered terminals
        let broker_name_lower = broker.name.to_lowercase();
        for term in discovered {
            let origin_str = read_origin(&term.terminal_dir).unwrap_or_default();
            let origin_lower = origin_str.to_lowercase();
            let friendly_lower = term.friendly_name.to_lowercase();
            let folder_lower = term.terminal_dir.to_string_lossy().to_lowercase();

            let matched = origin_lower.contains(&broker_name_lower)
                || friendly_lower.contains(&broker_name_lower)
                || folder_lower.contains(&broker_name_lower);

            if matched {
                let install_dir = if origin_str.is_empty() {
                    term.terminal_dir.clone()
                } else {
                    let p = PathBuf::from(&origin_str);
                    if p.is_file() {
                        return Some(p);
                    }
                    p
                };

                for exe in ["terminal64.exe", "terminal.exe"] {
                    let candidate = install_dir.join(exe);
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }

        None
    }

    fn update_broker_paths(
        &mut self,
        brokers: &[BrokerConfig],
        discovered: &[DiscoveredTerminal],
        force: bool,
    ) -> bool {
        let disc_fp = discovered_fingerprint(discovered);
        let mut any_resolved = false;

        for broker in brokers {
            let sig = (broker.terminal_path.as_deref(), disc_fp);
            let cached_entry = self.broker_terminals.get(&broker.id);
            let sig_matches = self
                .resolved_signatures
                .get(&broker.id)
                .is_some_and(|(p, fp)| p.as_deref() == sig.0 && *fp == sig.1);
            let is_unresolved = cached_entry.is_none_or(Option::is_none);
            let needs_resolution = !sig_matches || (force && is_unresolved);

            if needs_resolution {
                let resolved = Self::resolve_terminal_path(broker, discovered);
                let canon = resolved
                    .as_ref()
                    .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()));
                self.broker_terminals.insert(broker.id, resolved);
                self.canonical_terminals.insert(broker.id, canon);
                self.resolved_signatures
                    .insert(broker.id, (broker.terminal_path.clone(), disc_fp));
            }

            if self
                .canonical_terminals
                .get(&broker.id)
                .is_some_and(Option::is_some)
            {
                any_resolved = true;
            }
        }

        any_resolved
    }

    fn apply_running_map(&mut self, brokers: &[BrokerConfig], running_map: &HashMap<PathBuf, u32>) {
        for broker in brokers {
            let canon_opt = self
                .canonical_terminals
                .get(&broker.id)
                .and_then(|p| p.as_ref());
            let status = match canon_opt {
                None => TerminalProcessStatus::NotFound,
                Some(canon) => {
                    if let Some(&pid) = running_map.get(canon) {
                        TerminalProcessStatus::Running { pid }
                    } else {
                        TerminalProcessStatus::Stopped
                    }
                }
            };
            self.status_cache.insert(broker.id, status);
        }
    }

    /// Update terminal paths and process statuses for all configured brokers synchronously.
    pub fn poll_status(
        &mut self,
        brokers: &[BrokerConfig],
        discovered: &[DiscoveredTerminal],
        force: bool,
    ) {
        let now = Instant::now();
        if !force {
            if let Some(last) = self.last_scan {
                if now.duration_since(last) < self.scan_interval {
                    return;
                }
            }
        }
        self.last_scan = Some(now);

        let any_resolved = self.update_broker_paths(brokers, discovered, force);
        if !any_resolved {
            for broker in brokers {
                self.status_cache
                    .insert(broker.id, TerminalProcessStatus::NotFound);
            }
            return;
        }

        let running_map = query_running_terminals();
        self.apply_running_map(brokers, &running_map);
    }

    /// Non-blocking status poll for the UI thread: applies any completed background process scan
    /// and triggers a fresh background scan when `scan_interval` has elapsed.
    pub fn poll_status_async(
        &mut self,
        brokers: &[BrokerConfig],
        discovered: &[DiscoveredTerminal],
    ) {
        self.poll_status_async_inner(brokers, discovered, false);
    }

    /// Trigger an immediate non-blocking refresh of MT5 process statuses (e.g. after a launch click).
    pub fn request_async_refresh(
        &mut self,
        brokers: &[BrokerConfig],
        discovered: &[DiscoveredTerminal],
    ) {
        self.poll_status_async_inner(brokers, discovered, true);
    }

    fn poll_status_async_inner(
        &mut self,
        brokers: &[BrokerConfig],
        discovered: &[DiscoveredTerminal],
        force: bool,
    ) {
        // 1. Drain any completed scan result without blocking the UI thread.
        let mut latest_running = None;
        if let Some(worker) = &self.bg_worker {
            while let Ok(map) = worker.res_rx.try_recv() {
                latest_running = Some(map);
            }
        }
        if let Some(running_map) = latest_running {
            self.apply_running_map(brokers, &running_map);
        }

        let now = Instant::now();
        if !force {
            if let Some(last) = self.last_scan {
                if now.duration_since(last) < self.scan_interval {
                    return;
                }
            }
        }

        let any_resolved = self.update_broker_paths(brokers, discovered, force);
        if !any_resolved {
            self.last_scan = Some(now);
            for broker in brokers {
                self.status_cache
                    .insert(broker.id, TerminalProcessStatus::NotFound);
            }
            return;
        }

        // Seed initial status for newly discovered brokers before the first background scan returns.
        for broker in brokers {
            let has_path = self
                .canonical_terminals
                .get(&broker.id)
                .is_some_and(Option::is_some);
            self.status_cache.entry(broker.id).or_insert(if has_path {
                TerminalProcessStatus::Stopped
            } else {
                TerminalProcessStatus::NotFound
            });
        }

        if self.bg_worker.is_none() {
            self.bg_worker = BgPollWorker::spawn();
        }
        if let Some(worker) = &self.bg_worker {
            if worker.try_trigger() {
                self.last_scan = Some(now);
            }
        } else {
            // Fallback to synchronous scan only if OS thread creation failed.
            self.last_scan = Some(now);
            let running_map = query_running_terminals();
            self.apply_running_map(brokers, &running_map);
        }
    }

    #[must_use]
    pub fn get_status(&self, broker_id: BrokerId) -> TerminalProcessStatus {
        self.status_cache
            .get(&broker_id)
            .cloned()
            .unwrap_or(TerminalProcessStatus::NotFound)
    }

    #[cfg(test)]
    pub(crate) fn set_status_for_test(
        &mut self,
        broker_id: BrokerId,
        status: TerminalProcessStatus,
    ) {
        self.status_cache.insert(broker_id, status);
    }

    #[must_use]
    pub fn get_exe_path(&self, broker_id: BrokerId) -> Option<&PathBuf> {
        self.broker_terminals
            .get(&broker_id)
            .and_then(|p| p.as_ref())
    }

    /// Resolve the launch window mode for a given broker.
    #[must_use]
    pub const fn resolve_launch_mode(
        broker_id: BrokerId,
        normal_broker_id: Option<BrokerId>,
        default_minimized: bool,
    ) -> TerminalLaunchMode {
        if matches!(normal_broker_id, Some(id) if id == broker_id) {
            TerminalLaunchMode::Maximized
        } else if default_minimized {
            TerminalLaunchMode::Minimized
        } else {
            TerminalLaunchMode::Normal
        }
    }

    /// Launch terminal for a single broker with the specified window mode and target monitor.
    /// # Errors
    ///
    /// Returns a message when no executable path is known for the broker, or when the terminal
    /// process cannot be spawned.
    pub fn launch_with_mode_on_monitor(
        &mut self,
        broker_id: BrokerId,
        mode: TerminalLaunchMode,
        target_monitor: &Mt5DisplayMonitor,
    ) -> Result<u32, String> {
        let exe_path = self
            .get_exe_path(broker_id)
            .ok_or_else(|| format!("MT5 executable path not found for broker ID {broker_id}"))?
            .clone();

        let pid = launch_terminal_process(&exe_path, mode, target_monitor.clone())?;
        self.status_cache
            .insert(broker_id, TerminalProcessStatus::Running { pid });
        Ok(pid)
    }

    /// Launch terminal for a single broker with the specified window mode.
    /// # Errors
    ///
    /// Returns a message when no executable path is known for the broker, or when the terminal
    /// process cannot be spawned.
    pub fn launch_with_mode(
        &mut self,
        broker_id: BrokerId,
        mode: TerminalLaunchMode,
    ) -> Result<u32, String> {
        self.launch_with_mode_on_monitor(broker_id, mode, &Mt5DisplayMonitor::Primary)
    }

    /// Launch terminal for a single broker.
    /// # Errors
    ///
    /// Returns a message when no executable path is known for the broker, or when the terminal
    /// process cannot be spawned.
    pub fn launch(&mut self, broker_id: BrokerId, minimized: bool) -> Result<u32, String> {
        let mode = if minimized {
            TerminalLaunchMode::Minimized
        } else {
            TerminalLaunchMode::Normal
        };
        self.launch_with_mode(broker_id, mode)
    }

    /// Launch terminals for multiple brokers, placing and maximizing the selected normal-display broker
    /// on the specified monitor.
    pub fn launch_multiple_with_normal_on_monitor(
        &mut self,
        broker_ids: &[BrokerId],
        normal_broker_id: Option<BrokerId>,
        default_minimized: bool,
        target_monitor: &Mt5DisplayMonitor,
    ) -> Vec<(BrokerId, Result<u32, String>)> {
        let mut results = Vec::new();
        for &id in broker_ids {
            let mode = Self::resolve_launch_mode(id, normal_broker_id, default_minimized);
            results.push((
                id,
                self.launch_with_mode_on_monitor(id, mode, target_monitor),
            ));
        }
        results
    }

    /// Launch terminals for multiple brokers, launching the selected normal-display broker maximized.
    pub fn launch_multiple_with_normal(
        &mut self,
        broker_ids: &[BrokerId],
        normal_broker_id: Option<BrokerId>,
        default_minimized: bool,
    ) -> Vec<(BrokerId, Result<u32, String>)> {
        self.launch_multiple_with_normal_on_monitor(
            broker_ids,
            normal_broker_id,
            default_minimized,
            &Mt5DisplayMonitor::Primary,
        )
    }

    /// If the specified broker is already running and not minimized, move its main window
    /// to `target_monitor` and maximize it.
    pub fn apply_maximized_monitor_if_running(
        &self,
        broker_id: BrokerId,
        target_monitor: &Mt5DisplayMonitor,
    ) {
        if let Some(pid) = self.get_status(broker_id).pid() {
            reposition_running_terminal_to_monitor(pid, target_monitor);
        }
    }

    /// Launch terminals for multiple brokers.
    pub fn launch_multiple(
        &mut self,
        broker_ids: &[BrokerId],
        minimized: bool,
    ) -> Vec<(BrokerId, Result<u32, String>)> {
        self.launch_multiple_with_normal(broker_ids, None, minimized)
    }

    /// Request graceful close of terminal for a single broker.
    pub fn stop(&mut self, broker_id: BrokerId, timeout: Duration) {
        if let Some(pid) = self.get_status(broker_id).pid() {
            let _ = stop_terminal_process(pid, timeout);
        }
    }

    /// Request graceful close of terminals for multiple brokers.
    pub fn stop_multiple(&mut self, broker_ids: &[BrokerId], timeout: Duration) {
        for &id in broker_ids {
            self.stop(id, timeout);
        }
    }

    /// Request graceful close of terminals for multiple brokers and block until all have closed or timed out.
    pub fn stop_multiple_and_wait(&mut self, broker_ids: &[BrokerId], timeout: Duration) {
        let mut handles = Vec::new();
        for &id in broker_ids {
            if let Some(pid) = self.get_status(id).pid() {
                if let Some(handle) = stop_terminal_process(pid, timeout) {
                    handles.push(handle);
                }
            }
        }
        for handle in handles {
            let _ = handle.join();
        }
    }
}

// ---------------------------------------------------------------------------
// Platform-specific process management (Windows implementation)
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn eq_utf16_ascii_case(wide: &[u16], ascii: &str) -> bool {
    wide.len() == ascii.len()
        && wide
            .iter()
            .zip(ascii.bytes())
            .all(|(&w, b)| w <= 0x7f && (w as u8).eq_ignore_ascii_case(&b))
}

#[cfg(windows)]
fn query_running_terminals() -> HashMap<PathBuf, u32> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let mut result = HashMap::new();

    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return result;
        }

        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snapshot, &raw mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe_wide = &entry.szExeFile[..len];

                if eq_utf16_ascii_case(exe_wide, "terminal64.exe")
                    || eq_utf16_ascii_case(exe_wide, "terminal.exe")
                {
                    let pid = entry.th32ProcessID;
                    let process_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !process_handle.is_null() {
                        let mut path_buf = [0u16; 1024];
                        let mut path_len = path_buf.len() as u32;
                        if QueryFullProcessImageNameW(
                            process_handle,
                            0,
                            path_buf.as_mut_ptr(),
                            &raw mut path_len,
                        ) != 0
                        {
                            let full_path = PathBuf::from(std::ffi::OsString::from_wide(
                                &path_buf[..path_len as usize],
                            ));
                            let canon = full_path
                                .canonicalize()
                                .unwrap_or_else(|_| full_path.clone());
                            result.insert(canon, pid);
                        }
                        CloseHandle(process_handle);
                    }
                }

                if Process32NextW(snapshot, &raw mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snapshot);
    }

    result
}

#[cfg(not(windows))]
fn query_running_terminals() -> HashMap<PathBuf, u32> {
    HashMap::new()
}

#[cfg(windows)]
fn launch_terminal_process(
    exe_path: &Path,
    mode: TerminalLaunchMode,
    target_monitor: Mt5DisplayMonitor,
) -> Result<u32, String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{
        PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNORMAL,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateProcessW(
            lpApplicationName: *const u16,
            lpCommandLine: *mut u16,
            lpProcessAttributes: *const std::ffi::c_void,
            lpThreadAttributes: *const std::ffi::c_void,
            bInheritHandles: BOOL,
            dwCreationFlags: u32,
            lpEnvironment: *const std::ffi::c_void,
            lpCurrentDirectory: *const u16,
            lpStartupInfo: *const STARTUPINFOW,
            lpProcessInformation: *mut PROCESS_INFORMATION,
        ) -> BOOL;
    }

    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    si.dwFlags = STARTF_USESHOWWINDOW;
    si.wShowWindow = match mode {
        TerminalLaunchMode::Minimized => SW_SHOWMINNOACTIVE as u16,
        TerminalLaunchMode::Normal => SW_SHOWNORMAL as u16,
        TerminalLaunchMode::Maximized => SW_SHOWMAXIMIZED as u16,
    };

    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };

    let cmd_str = format!("\"{}\"", exe_path.display());
    let mut cmd_wide: Vec<u16> = cmd_str.encode_utf16().chain(std::iter::once(0)).collect();

    let work_dir_wide: Option<Vec<u16>> = exe_path.parent().map(|p| {
        p.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    });
    let work_dir_ptr = work_dir_wide
        .as_ref()
        .map_or(std::ptr::null(), std::vec::Vec::as_ptr);

    let success = unsafe {
        CreateProcessW(
            std::ptr::null(),
            cmd_wide.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
            0,
            std::ptr::null_mut(),
            work_dir_ptr,
            &raw const si,
            &raw mut pi,
        )
    };

    if success != 0 {
        let pid = pi.dwProcessId;
        unsafe {
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
        log::info!(
            "[TerminalManager] Launched MT5 terminal (PID: {}) at '{}' (mode: {:?}, monitor: {:?})",
            pid,
            exe_path.display(),
            mode,
            target_monitor
        );
        if mode == TerminalLaunchMode::Maximized {
            spawn_maximize_watcher(pid, target_monitor);
        }
        Ok(pid)
    } else {
        let err = unsafe { GetLastError() };
        Err(format!(
            "Failed to launch MT5 process at '{}' (Windows error code: {})",
            exe_path.display(),
            err
        ))
    }
}

#[cfg(windows)]
fn find_mt5_main_window(pid: u32) -> windows_sys::Win32::Foundation::HWND {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetAncestor, GetClassNameW, GetWindow, GetWindowLongW,
        GetWindowThreadProcessId, IsWindowVisible, GA_ROOT, GWL_STYLE, GW_OWNER, WS_CAPTION,
        WS_MAXIMIZEBOX,
    };

    #[repr(C)]
    struct Search {
        pid: u32,
        found: HWND,
    }

    unsafe extern "system" fn find_main_window_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam as *mut Search);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid != search.pid {
            return 1;
        }
        if GetAncestor(hwnd, GA_ROOT) != hwnd || IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        if !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if (style & WS_CAPTION) != WS_CAPTION || (style & WS_MAXIMIZEBOX) == 0 {
            return 1;
        }
        let mut class_buf = [0u16; 32];
        let len = GetClassNameW(hwnd, class_buf.as_mut_ptr(), class_buf.len() as i32);
        if len > 0
            && class_buf[..len as usize]
                .iter()
                .copied()
                .eq("#32770".encode_utf16())
        {
            return 1;
        }
        search.found = hwnd;
        0
    }

    let mut search = Search {
        pid,
        found: std::ptr::null_mut(),
    };
    unsafe {
        EnumWindows(
            Some(find_main_window_proc),
            std::ptr::from_mut(&mut search) as LPARAM,
        );
    }
    search.found
}

/// Ensures `hwnd` is placed on `target_monitor` (if specified) and maximized.
/// Returns `true` when the window is already on the target monitor and zoomed.
#[cfg(windows)]
unsafe fn ensure_hwnd_on_monitor_and_maximized(
    hwnd: windows_sys::Win32::Foundation::HWND,
    target_monitor: &Mt5DisplayMonitor,
) -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        MonitorFromPoint, MonitorFromWindow, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, IsZoomed, SetWindowPos, ShowWindow, ShowWindowAsync, SWP_NOACTIVATE,
        SWP_NOZORDER, SW_MAXIMIZE, SW_RESTORE,
    };

    let monitors = crate::ui::dpi::list_monitors();
    if let Some([wl, wt, wr, wb]) =
        crate::ui::dpi::resolve_target_monitor_work_rect(target_monitor, &monitors)
    {
        let target_hmon = MonitorFromPoint(
            POINT {
                x: (wl + wr) / 2,
                y: (wt + wb) / 2,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let curr_hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let is_zoomed = IsZoomed(hwnd) != 0;

        if curr_hmon != target_hmon {
            if is_zoomed {
                ShowWindow(hwnd, SW_RESTORE);
            }
            let mut rect: RECT = std::mem::zeroed();
            let (cur_w, cur_h) = if GetWindowRect(hwnd, &raw mut rect) != 0 {
                (
                    (rect.right - rect.left).max(640),
                    (rect.bottom - rect.top).max(480),
                )
            } else {
                (1024, 720)
            };
            let work_w = (wr - wl).max(640);
            let work_h = (wb - wt).max(480);
            let w = cur_w.min((work_w - 80).max(640));
            let h = cur_h.min((work_h - 80).max(480));
            let x = wl + ((work_w - w) / 2).max(0);
            let y = wt + ((work_h - h) / 2).max(0);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            ShowWindow(hwnd, SW_MAXIMIZE);
            return false;
        } else if !is_zoomed {
            ShowWindowAsync(hwnd, SW_MAXIMIZE);
            return false;
        }
        true
    } else if IsZoomed(hwnd) == 0 {
        ShowWindowAsync(hwnd, SW_MAXIMIZE);
        false
    } else {
        true
    }
}

/// Ensures an MT5 terminal launched in `Maximized` mode is placed on `target_monitor`
/// and ends up maximized even if `terminal64.exe` restores its own `terminal.ini` placement.
#[cfg(windows)]
fn spawn_maximize_watcher(pid: u32, target_monitor: Mt5DisplayMonitor) {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    std::thread::spawn(move || unsafe {
        let process_handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        let mut stable_ticks: u32 = 0;

        for _ in 0..150 {
            if !process_handle.is_null() && WaitForSingleObject(process_handle, 0) != WAIT_TIMEOUT {
                break;
            }

            let hwnd = find_mt5_main_window(pid);
            if !hwnd.is_null() {
                if ensure_hwnd_on_monitor_and_maximized(hwnd, &target_monitor) {
                    stable_ticks += 1;
                    if stable_ticks >= 5 {
                        break;
                    }
                } else {
                    stable_ticks = 0;
                }
            }

            std::thread::sleep(Duration::from_millis(100));
        }

        if !process_handle.is_null() {
            CloseHandle(process_handle);
        }
    });
}

#[cfg(windows)]
fn reposition_running_terminal_to_monitor(pid: u32, target_monitor: &Mt5DisplayMonitor) {
    use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;

    let hwnd = find_mt5_main_window(pid);
    if !hwnd.is_null() {
        unsafe {
            if IsIconic(hwnd) == 0 {
                let _ = ensure_hwnd_on_monitor_and_maximized(hwnd, target_monitor);
            }
        }
    }
}

#[cfg(not(windows))]
fn reposition_running_terminal_to_monitor(_pid: u32, _target_monitor: &Mt5DisplayMonitor) {}

#[cfg(not(windows))]
fn launch_terminal_process(
    exe_path: &Path,
    _mode: TerminalLaunchMode,
    _target_monitor: Mt5DisplayMonitor,
) -> Result<u32, String> {
    Err(format!(
        "Terminal process launching is only supported on Windows: {}",
        exe_path.display()
    ))
}

#[cfg(windows)]
fn stop_terminal_process(pid: u32, timeout: Duration) -> Option<JoinHandle<()>> {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetAncestor, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
        PostMessageW, GA_ROOT, GW_OWNER, WM_CLOSE,
    };

    #[repr(C)]
    struct CloseSearch {
        pid: u32,
        posted_primary: u32,
    }

    unsafe extern "system" fn enum_primary_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam as *mut CloseSearch);
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid == search.pid
            && GetAncestor(hwnd, GA_ROOT) == hwnd
            && GetWindow(hwnd, GW_OWNER).is_null()
            && IsWindowVisible(hwnd) != 0
        {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            search.posted_primary += 1;
        }
        1
    }

    unsafe extern "system" fn enum_fallback_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let target_pid = lparam as u32;
        let mut win_pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &raw mut win_pid);
        if win_pid == target_pid && GetAncestor(hwnd, GA_ROOT) == hwnd {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        1
    }

    Some(std::thread::spawn(move || unsafe {
        log::info!("[TerminalManager] Posting WM_CLOSE to MT5 terminal (PID: {pid})...");
        let mut search = CloseSearch {
            pid,
            posted_primary: 0,
        };
        EnumWindows(
            Some(enum_primary_windows_proc),
            std::ptr::from_mut(&mut search) as LPARAM,
        );
        if search.posted_primary == 0 {
            EnumWindows(Some(enum_fallback_windows_proc), pid as LPARAM);
        }

        let process_handle = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid);
        if process_handle.is_null() {
            return;
        }

        let timeout_ms = timeout.as_millis().min(u128::from(u32::MAX)) as u32;
        let wait_res = WaitForSingleObject(process_handle, timeout_ms);

        if wait_res == WAIT_TIMEOUT {
            log::warn!(
                "[TerminalManager] MT5 terminal (PID: {pid}) did not close within {timeout:?}; force terminating..."
            );
            TerminateProcess(process_handle, 1);
        } else {
            log::info!("[TerminalManager] MT5 terminal (PID: {pid}) exited cleanly.");
        }
        CloseHandle(process_handle);
    }))
}

#[cfg(not(windows))]
fn stop_terminal_process(_pid: u32, _timeout: Duration) -> Option<JoinHandle<()>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[test]
    fn test_resolve_terminal_path_override() {
        let dir = tempdir().unwrap();
        let exe = dir.path().join("terminal64.exe");
        fs::write(&exe, "").unwrap();

        let broker = BrokerConfig {
            terminal_path: Some(exe.to_string_lossy().to_string()),
            ..BrokerConfig::default()
        };

        let discovered = Vec::new();
        let resolved = TerminalManager::resolve_terminal_path(&broker, &discovered);
        assert_eq!(resolved, Some(exe));
    }

    #[test]
    fn test_resolve_terminal_path_discovery() {
        let dir = tempdir().unwrap();
        let term_dir = dir.path().join("terminal_folder");
        fs::create_dir_all(&term_dir).unwrap();
        let exe = term_dir.join("terminal64.exe");
        fs::write(&exe, "").unwrap();

        // Write origin.txt pointing to term_dir
        fs::write(
            term_dir.join("origin.txt"),
            term_dir.to_string_lossy().as_bytes(),
        )
        .unwrap();

        let broker = BrokerConfig {
            name: "MyBroker".to_string(),
            ..BrokerConfig::default()
        };

        let discovered = vec![DiscoveredTerminal {
            friendly_name: "MyBroker MT5 (12345678)".to_string(),
            terminal_dir: term_dir.clone(),
            mql5_dir: term_dir.join("MQL5"),
        }];

        let resolved = TerminalManager::resolve_terminal_path(&broker, &discovered);
        assert_eq!(resolved, Some(exe));
    }

    #[test]
    fn test_terminal_process_status_helpers() {
        let running = TerminalProcessStatus::Running { pid: 42 };
        assert!(running.is_running());
        assert_eq!(running.pid(), Some(42));

        let stopped = TerminalProcessStatus::Stopped;
        assert!(!stopped.is_running());
        assert_eq!(stopped.pid(), None);

        let not_found = TerminalProcessStatus::NotFound;
        assert!(!not_found.is_running());
        assert_eq!(not_found.pid(), None);
    }

    #[test]
    fn test_launch_multiple_with_normal_broker() {
        let mut tm = TerminalManager::new();
        let broker_ids = vec![1, 2, 3];
        // Terminals are not resolved yet, so launch will return Err for each
        let results = tm.launch_multiple_with_normal(&broker_ids, Some(1), true);
        assert_eq!(results.len(), 3);
        assert_eq!(results[0].0, 1);
        assert_eq!(results[1].0, 2);
        assert_eq!(results[2].0, 3);
        assert!(results[0].1.is_err());
        assert!(results[1].1.is_err());
        assert!(results[2].1.is_err());

        // Normal launch_multiple delegates with None
        let results2 = tm.launch_multiple(&broker_ids, true);
        assert_eq!(results2.len(), 3);
    }

    #[test]
    fn test_resolve_launch_mode_maximizes_selected_broker() {
        assert_eq!(
            TerminalManager::resolve_launch_mode(5, Some(5), true),
            TerminalLaunchMode::Maximized
        );
        assert_eq!(
            TerminalManager::resolve_launch_mode(5, Some(5), false),
            TerminalLaunchMode::Maximized
        );
        assert_eq!(
            TerminalManager::resolve_launch_mode(2, Some(5), true),
            TerminalLaunchMode::Minimized
        );
        assert_eq!(
            TerminalManager::resolve_launch_mode(2, Some(5), false),
            TerminalLaunchMode::Normal
        );
        assert_eq!(
            TerminalManager::resolve_launch_mode(2, None, true),
            TerminalLaunchMode::Minimized
        );
        assert_eq!(
            TerminalManager::resolve_launch_mode(2, None, false),
            TerminalLaunchMode::Normal
        );
    }
}
