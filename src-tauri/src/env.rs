// WorkBuddy 环境探测：调试端口、进程、安装位置，以及启动/重启。
// 对应原 server.mjs 的 checkEnv / findWorkBuddyExe / launchWorkBuddy / killWorkBuddy。
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::models::{AppConfig, CmdError, EnvInfo, ProbeInfo};
use crate::state::{AppState, ExeCache, ProbeCache};

const PROBE_TTL_MS: u128 = 3000;
const EXE_TTL_MS: u128 = 30_000;
const LAUNCH_WAIT_SECS: u64 = 45;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub async fn collect(state: &AppState) -> EnvInfo {
    let config = crate::store::read_config(state);
    let port = if config.cdp_port == 0 { crate::cdp::DEFAULT_PORT } else { config.cdp_port };

    let title = crate::cdp::probe_page_title(port).await;
    let cdp = title.is_some();

    let (exe_path, exe_source) = find_exe(state, &config, false);
    let probe = probe_process(state);

    // 调试端口能连上就一定是活着的
    let running = cdp || probe.process || exe_source == "正在运行的 WorkBuddy";
    let via = if !probe.via.is_empty() {
        probe.via.clone()
    } else if cdp {
        "cdp".to_string()
    } else {
        String::new()
    };

    EnvInfo {
        cdp,
        running,
        port,
        app_title: title.unwrap_or_default(),
        installed: !exe_path.is_empty(),
        exe_path,
        exe_source,
        probe: Some(ProbeInfo {
            process: probe.process,
            via,
            conclusive: probe.conclusive || cdp,
            errors: probe.errors.into_iter().take(3).collect(),
        }),
    }
}

pub fn probe_process(state: &AppState) -> ProbeInfo {
    if let Ok(cache) = state.probe_cache.lock() {
        if let Some(cached) = cache.as_ref() {
            if cached.at.elapsed().as_millis() < PROBE_TTL_MS {
                return cached.info.clone();
            }
        }
    }

    let system = sysinfo::System::new_all();
    let mut found = false;
    for process in system.processes().values() {
        let name = process.name().to_string_lossy();
        if name.eq_ignore_ascii_case("WorkBuddy.exe") || name.eq_ignore_ascii_case("WorkBuddy") {
            found = true;
            break;
        }
    }

    let info = ProbeInfo {
        process: found,
        via: "sysinfo".into(),
        conclusive: true,
        errors: if found { Vec::new() } else { vec!["sysinfo: 没有 WorkBuddy 进程".into()] },
    };
    if let Ok(mut cache) = state.probe_cache.lock() {
        *cache = Some(ProbeCache { info: info.clone(), at: std::time::Instant::now() });
    }
    info
}

fn process_exe_path() -> Option<String> {
    let system = sysinfo::System::new_all();
    for process in system.processes().values() {
        let name = process.name().to_string_lossy();
        if name.eq_ignore_ascii_case("WorkBuddy.exe") || name.eq_ignore_ascii_case("WorkBuddy") {
            if let Some(exe) = process.exe() {
                return Some(exe.to_string_lossy().to_string());
            }
        }
    }
    None
}

fn is_workbuddy_exe(path: &str) -> bool {
    if path.is_empty() {
        return false;
    }
    let file = Path::new(path);
    let name = file.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.ends_with("workbuddy.exe") && file.exists()
}

#[cfg(windows)]
fn reg_default(sub_key: &str) -> String {
    use winreg::enums::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    for hive in [HKEY_CLASSES_ROOT, HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if let Ok(key) = RegKey::predef(hive).open_subkey(sub_key) {
            if let Ok(value) = key.get_value::<String, _>("") {
                return value;
            }
        }
    }
    String::new()
}

#[cfg(not(windows))]
fn reg_default(_sub_key: &str) -> String {
    String::new()
}

/// 注册表里登记的启动命令可能是带引号的命令行，取出可执行文件路径
fn exe_from_command(command: &str) -> String {
    let trimmed = command.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    trimmed.split_whitespace().next().unwrap_or("").to_string()
}

fn registry_candidates() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let command = reg_default(r"workbuddy\shell\open\command");
    if !command.is_empty() {
        out.push((exe_from_command(&command), "系统注册的 workbuddy:// 打开方式".to_string()));
    }
    let app_path = reg_default(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\WorkBuddy.exe");
    if !app_path.is_empty() {
        out.push((exe_from_command(&app_path), "注册表 App Paths".to_string()));
    }
    out
}

fn common_dir_candidates() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for key in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(key) {
            out.push((
                Path::new(&base).join("WorkBuddy").join("WorkBuddy.exe").to_string_lossy().to_string(),
                "常见安装目录".to_string(),
            ));
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        out.push((
            Path::new(&local).join("Programs").join("WorkBuddy").join("WorkBuddy.exe").to_string_lossy().to_string(),
            "常见安装目录".to_string(),
        ));
    }
    out
}

pub fn find_exe(state: &AppState, config: &AppConfig, force: bool) -> (String, String) {
    if !force {
        if let Ok(cache) = state.exe_cache.lock() {
            if let Some(cached) = cache.as_ref() {
                if cached.at.elapsed().as_millis() < EXE_TTL_MS && !cached.path.is_empty() {
                    return (cached.path.clone(), cached.source.clone());
                }
            }
        }
    }

    let mut candidates: Vec<(String, String)> = Vec::new();
    if !config.workbuddy_exe.is_empty() {
        candidates.push((config.workbuddy_exe.clone(), "设置里填的路径".to_string()));
    }
    candidates.extend(registry_candidates());
    candidates.extend(common_dir_candidates());
    if let Some(path) = process_exe_path() {
        candidates.push((path, "正在运行的 WorkBuddy".to_string()));
    }

    for (path, source) in candidates {
        if is_workbuddy_exe(&path) {
            if let Ok(mut cache) = state.exe_cache.lock() {
                *cache = Some(ExeCache { path: path.clone(), source: source.clone(), at: std::time::Instant::now() });
            }
            return (path, source);
        }
    }

    if let Ok(mut cache) = state.exe_cache.lock() {
        *cache = Some(ExeCache { path: String::new(), source: String::new(), at: std::time::Instant::now() });
    }
    (String::new(), String::new())
}

/// WorkBuddy 的所有进程 pid（Electron 有主进程 + 渲染进程，窗口挂在其中一个上）
fn workbuddy_pids() -> Vec<u32> {
    let system = sysinfo::System::new_all();
    system
        .processes()
        .iter()
        .filter(|(_, process)| {
            let name = process.name().to_string_lossy();
            name.eq_ignore_ascii_case("WorkBuddy.exe") || name.eq_ignore_ascii_case("WorkBuddy")
        })
        .map(|(pid, _)| pid.as_u32())
        .collect()
}

#[cfg(windows)]
struct WindowSearch {
    pids: Vec<u32>,
    /// 标题里带 WorkBuddy 的窗口（最可信）
    found: Option<windows_sys::Win32::Foundation::HWND>,
    /// 只是「有标题」的兜底候选
    fallback: Option<windows_sys::Win32::Foundation::HWND>,
}

#[cfg(windows)]
unsafe extern "system" fn enum_window_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::core::BOOL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowTextW, GetWindowThreadProcessId,
    };

    let search = &mut *(lparam as *mut WindowSearch);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if !search.pids.contains(&pid) {
        return 1;
    }

    let mut buffer = [0u16; 256];
    let len = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
    if len <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&buffer[..len as usize]);

    if title.contains("WorkBuddy") {
        search.found = Some(hwnd);
        return 0; // 找到主窗口就停
    }
    if search.fallback.is_none() {
        search.fallback = Some(hwnd);
    }
    1
}

/// 把 WorkBuddy 窗口还原并切到前台。CDP 的 Page.bringToFront 只激活渲染页，
/// 在 Electron 上不会触发 Windows 的前台切换，所以这里直接调 Win32。
#[cfg(windows)]
pub fn focus_workbuddy() -> Result<(), CmdError> {
    use windows_sys::Win32::Foundation::LPARAM;
    use windows_sys::Win32::System::Threading::AttachThreadInput;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
        IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    let pids = workbuddy_pids();
    if pids.is_empty() {
        return Err(CmdError::new("NOT_RUNNING", "WorkBuddy 没在运行"));
    }

    let mut search = WindowSearch { pids, found: None, fallback: None };
    unsafe {
        EnumWindows(Some(enum_window_proc), &mut search as *mut WindowSearch as LPARAM);
    }
    let Some(hwnd) = search.found.or(search.fallback) else {
        crate::append_log("[focus] 没有找到 WorkBuddy 窗口（可能已被销毁）");
        return Err(CmdError::new("NO_WINDOW", "没找到 WorkBuddy 主窗口"));
    };

    unsafe {
        // 关窗到托盘时窗口只是隐藏了：先 SW_SHOW 叫出来，再处理最小化
        if IsWindowVisible(hwnd) == 0 {
            ShowWindow(hwnd, SW_SHOW);
        }
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }

        // Windows 的前台锁：调用方不是前台进程时 SetForegroundWindow 可能只闪一下任务栏。
        // 临时把自己和前台窗口的输入队列连起来，再激活。
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, std::ptr::null_mut());
        let target_thread = GetWindowThreadProcessId(hwnd, std::ptr::null_mut());
        if foreground_thread != target_thread {
            AttachThreadInput(foreground_thread, target_thread, 1);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            AttachThreadInput(foreground_thread, target_thread, 0);
        } else {
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }

        let activated = SetForegroundWindow(hwnd);
        let now = GetForegroundWindow();
        crate::append_log(&format!(
            "[focus] 激活 WorkBuddy hwnd={hwnd:p} result={activated} foreground={now:p}"
        ));
    }

    Ok(())
}

#[cfg(not(windows))]
pub fn focus_workbuddy() -> Result<(), CmdError> {
    Err(CmdError::new("UNSUPPORTED", "当前平台不支持窗口激活"))
}

pub fn launch_workbuddy(exe: &str, port: u16) -> Result<u32, CmdError> {
    let mut command = Command::new(exe);
    command
        .arg(format!("--remote-debugging-port={port}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // 关键：清掉这个变量，否则 Electron 会跑成 node，界面闪退
    command.env_remove("ELECTRON_RUN_AS_NODE");
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    let child = command
        .spawn()
        .map_err(|e| CmdError::new("LAUNCH_FAILED", format!("启动 WorkBuddy 失败：{e}")))?;
    Ok(child.id())
}

pub fn kill_workbuddy() {
    let mut command = Command::new("taskkill");
    command
        .args(["/IM", "WorkBuddy.exe", "/F"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let _ = command.status();
}

pub async fn wait_port(port: u16, timeout: Duration) -> bool {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if crate::cdp::probe_page_title(port).await.is_some() {
            return true;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    false
}

pub async fn restart(state: &AppState) -> Result<(bool, u16, u32), CmdError> {
    let config = crate::store::read_config(state);
    let port = if config.cdp_port == 0 { crate::cdp::DEFAULT_PORT } else { config.cdp_port };
    let (exe, _) = find_exe(state, &config, true);
    if exe.is_empty() {
        return Err(CmdError::new("NEED_EXE", "没有找到 WorkBuddy 的安装位置"));
    }

    kill_workbuddy();
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let pid = launch_workbuddy(&exe, port)?;
    let ok = wait_port(port, Duration::from_secs(LAUNCH_WAIT_SECS)).await;
    Ok((ok, port, pid))
}
