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
/// 关掉 WorkBuddy 后最多等这么久，确认进程真的退干净再启动新实例
const KILL_WAIT_SECS: u64 = 10;

/// WorkBuddy 主程序（Electron）的进程名。
///
/// 5.12 起安装目录根下的 `WorkBuddy.exe` 只是启动器，真正开窗口、接调试端口的
/// 是 `versions/<版本>/WorkBuddy-app.exe`。更新服务（WorkBuddyUpdateService）、
/// 远程服务（Workbuddy Remote Service）、卸载程序都不算主程序，不能一起关掉。
fn is_main_process_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(lower.as_str(), "workbuddy" | "workbuddy.exe" | "workbuddy-app" | "workbuddy-app.exe")
}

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
        if is_main_process_name(&name) {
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
        if is_main_process_name(&name) {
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
    // 根目录的启动器和 versions/<版本> 下的 WorkBuddy-app.exe 都算
    // （手动「浏览…」也可能选到后者）
    matches!(name.as_str(), "workbuddy.exe" | "workbuddy-app.exe") && file.exists()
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
            is_main_process_name(&name)
        })
        .map(|(pid, _)| pid.as_u32())
        .collect()
}

/// 主界面页面报告的内容区尺寸（DIP）。
///
/// WorkBuddy 的主窗口、office 窗口、设置窗口标题和类名都可能一样，只看窗口
/// 属性分不出来；主界面页面里的 innerWidth/innerHeight 对应窗口客户区，
/// 和 GetClientRect + GetDpiForWindow 算出的 DIP 尺寸能精确对上。
#[derive(Clone, Copy, Debug)]
pub struct WindowSizeHint {
    pub width: f64,
    pub height: f64,
}

/// 上一次确认过的主窗口句柄。
///
/// 没有 CDP 尺寸提示时（WorkBuddy 没开调试端口），主窗口收进托盘后和隐藏的
/// office 窗口在标题、类名、样式、可见性上完全一样，只能靠上次的选择兜底。
#[cfg(windows)]
static LAST_MAIN_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub async fn window_hint(client: &crate::cdp::Client) -> Option<WindowSizeHint> {
    let value = client.evaluate("({ w: innerWidth, h: innerHeight })").await.ok()?;
    let width = value.get("w")?.as_f64()?;
    let height = value.get("h")?.as_f64()?;
    if width < 1.0 || height < 1.0 {
        return None;
    }
    Some(WindowSizeHint { width, height })
}

/// 一个顶层窗口候选。
///
/// WorkBuddy 的设置页等辅助窗口和主窗口全都很像：同一个进程、类名都是
/// `Chrome_WidgetWin_1`、标题都是 `WorkBuddy`。所以不能「第一个标题命中就收工」
/// ——设置窗口开着时它往往在 z-order 最上面，会先把设置窗口当成主窗口。
///
/// 排序：CDP 内容区尺寸匹配 > 标题带 WorkBuddy > Electron 主窗口类名 >
/// 有最小化按钮 > 可见 > 面积更大。设置页按 windowControls=close,maximize
/// 创建，没有 WS_MINIMIZEBOX，这条能把主窗口和它区分开；主窗口收进托盘时
/// 和隐藏的空白 office 窗口属性完全一样，所以还留了上次选中窗口的缓存。
#[cfg(windows)]
#[derive(Clone)]
struct WindowCandidate {
    hwnd: windows_sys::Win32::Foundation::HWND,
    title: String,
    title_match: bool,
    is_widget: bool,
    min_box: bool,
    visible: bool,
    /// 内容区尺寸和主界面页面的 innerWidth/innerHeight 对上了
    hint_match: bool,
    area: i64,
}

#[cfg(windows)]
impl WindowCandidate {
    fn rank(&self) -> (bool, bool, bool, bool, bool, i64) {
        (
            self.hint_match,
            self.title_match,
            self.is_widget,
            self.min_box,
            self.visible,
            self.area,
        )
    }
}

#[cfg(windows)]
struct WindowSearch {
    pids: Vec<u32>,
    /// 主界面页面报告的内容区尺寸，用来精确锁定主窗口（拿不到时退回结构特征）
    hint: Option<WindowSizeHint>,
    /// 上次确认的主窗口句柄；枚举时单独留一份，避免它没排进 best 就被丢掉
    cached_hwnd: isize,
    cached: Option<WindowCandidate>,
    /// 正常的、有标题的候选
    best: Option<WindowCandidate>,
    /// 标题暂时为空的兜底（窗口刚创建、标题还没写上去）
    blank: Option<WindowCandidate>,
}

#[cfg(windows)]
fn read_window_text(hwnd: windows_sys::Win32::Foundation::HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW;

    let mut buffer = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..len as usize])
    }
}

#[cfg(windows)]
fn read_window_class(hwnd: windows_sys::Win32::Foundation::HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let mut buffer = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(&buffer[..len as usize])
    }
}

/// 窗口「还原后」的面积：最小化 / 收到托盘时 GetWindowRect 不可靠，
/// GetWindowPlacement 的 rcNormalPosition 才是用户看到的那个尺寸。
#[cfg(windows)]
fn window_normal_area(hwnd: windows_sys::Win32::Foundation::HWND) -> i64 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, WINDOWPLACEMENT,
    };

    let mut placement =
        WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    if unsafe { GetWindowPlacement(hwnd, &mut placement) } != 0 {
        let rect = placement.rcNormalPosition;
        let area = (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64;
        if area > 0 {
            return area;
        }
    }

    let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
        (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64
    } else {
        0
    }
}

/// 客户区尺寸的两种解释：
/// - raw：本进程 DPI-unaware 时，Windows 已经把尺寸虚拟化成 96 DPI 逻辑像素；
/// - dip：本进程 DPI-aware 时，客户区是物理像素，再按窗口 DPI 除回 DIP。
///
/// 主界面页面的 innerWidth/innerHeight 是 DIP，两种都拿来比一次，
/// 就不用关心本进程的 DPI 感知模式。
#[cfg(windows)]
fn client_size_matches(hwnd: windows_sys::Win32::Foundation::HWND, hint: WindowSizeHint) -> bool {
    let Some((raw, dip)) = window_client_sizes(hwnd) else {
        return false;
    };
    let matches = |size: (f64, f64)| {
        (size.0 - hint.width).abs() <= 2.0 && (size.1 - hint.height).abs() <= 2.0
    };
    matches(raw) || matches(dip)
}

#[cfg(windows)]
fn window_client_sizes(
    hwnd: windows_sys::Win32::Foundation::HWND,
) -> Option<((f64, f64), (f64, f64))> {
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    let mut rect: windows_sys::Win32::Foundation::RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        return None;
    }
    let scale = dpi as f64 / 96.0;
    let raw = ((rect.right - rect.left) as f64, (rect.bottom - rect.top) as f64);
    Some((raw, (raw.0 / scale, raw.1 / scale)))
}

#[cfg(windows)]
unsafe extern "system" fn enum_window_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::core::BOOL {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, GWL_STYLE,
        WS_EX_TOOLWINDOW, WS_MINIMIZEBOX,
    };

    let search = &mut *(lparam as *mut WindowSearch);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if !search.pids.contains(&pid) {
        return 1;
    }

    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if ex_style & WS_EX_TOOLWINDOW != 0 {
        return 1;
    }

    let class = read_window_class(hwnd);
    let title = read_window_text(hwnd);
    // 输入法 / 输入法 UI 不是应用窗口
    if class == "IME" || class == "MSCTFIME UI" {
        return 1;
    }
    let lower = title.to_ascii_lowercase();
    if lower.contains("devtools") || title.contains("开发者工具") {
        return 1;
    }

    let area = window_normal_area(hwnd);
    if area <= 0 {
        return 1;
    }
    let is_widget = class == "Chrome_WidgetWin_1";
    let min_box = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_MINIMIZEBOX != 0;
    let visible = IsWindowVisible(hwnd) != 0;
    let hint_match = search
        .hint
        .map_or(false, |hint| client_size_matches(hwnd, hint));

    if title.is_empty() {
        if is_widget {
            let candidate = WindowCandidate {
                hwnd,
                title,
                title_match: false,
                is_widget,
                min_box,
                visible,
                hint_match,
                area,
            };
            if search.cached_hwnd != 0 && hwnd as isize == search.cached_hwnd {
                search.cached = Some(candidate.clone());
            }
            if search.blank.as_ref().map_or(true, |blank| candidate.area > blank.area) {
                search.blank = Some(candidate);
            }
        }
        return 1;
    }

    let title_match = lower.contains("workbuddy");
    if !title_match && !is_widget {
        return 1;
    }
    let candidate = WindowCandidate {
        hwnd,
        title,
        title_match,
        is_widget,
        min_box,
        visible,
        hint_match,
        area,
    };
    if search.cached_hwnd != 0 && hwnd as isize == search.cached_hwnd {
        search.cached = Some(candidate.clone());
    }
    if search.best.as_ref().map_or(true, |best| candidate.rank() > best.rank()) {
        search.best = Some(candidate);
    }
    1
}

/// 把 WorkBuddy 窗口还原并切到前台。CDP 的 Page.bringToFront 只激活渲染页，
/// 在 Electron 上不会触发 Windows 的前台切换，所以这里直接调 Win32。
#[cfg(windows)]
pub fn focus_workbuddy(hint: Option<WindowSizeHint>) -> Result<(), CmdError> {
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

    let cached = LAST_MAIN_HWND.load(std::sync::atomic::Ordering::Relaxed);
    let mut search = WindowSearch {
        pids,
        hint,
        cached_hwnd: cached,
        cached: None,
        best: None,
        blank: None,
    };
    unsafe {
        EnumWindows(Some(enum_window_proc), &mut search as *mut WindowSearch as LPARAM);
    }

    // 能用尺寸提示匹配到窗口时以它为准；没有提示、或提示没匹配上（例如主窗口
    // 最小化后客户区变成 0）时，优先沿用上次确认过的主窗口。
    let hint_matched = search.best.as_ref().map_or(false, |c| c.hint_match);
    let chosen = if hint.is_none() || !hint_matched {
        search.cached.or(search.best).or(search.blank)
    } else {
        search.best.or(search.blank)
    };
    let Some(chosen) = chosen else {
        crate::append_log("[focus] 没有找到 WorkBuddy 窗口（可能已被销毁）");
        return Err(CmdError::new("NO_WINDOW", "没找到 WorkBuddy 主窗口"));
    };
    let hwnd = chosen.hwnd;
    LAST_MAIN_HWND.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
    crate::append_log(&format!(
        "[focus] 选中 hwnd={hwnd:p} title={:?} hint={hint:?} hint_match={} title_match={} widget={} minbox={} visible={} area={}",
        chosen.title,
        chosen.hint_match,
        chosen.title_match,
        chosen.is_widget,
        chosen.min_box,
        chosen.visible,
        chosen.area
    ));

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

/// 允许 WorkBuddy 进程把窗口切到前台。
///
/// 用户点「切到 WorkBuddy」时，测试台窗口是前台进程；Windows 的前台锁允许
/// 前台进程把这份权限转交给 WorkBuddy，之后 CDP 的 Page.bringToFront
/// 才能真正把对应窗口激活，而不是只激活渲染页。
#[cfg(windows)]
pub fn allow_workbuddy_foreground() {
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    for pid in workbuddy_pids() {
        unsafe {
            AllowSetForegroundWindow(pid);
        }
    }
}

#[cfg(not(windows))]
pub fn allow_workbuddy_foreground() {}

/// 在 Page.bringToFront 之后，把当前前台窗口认成主窗口。
///
/// 只有在有主界面尺寸提示、前台窗口属于 WorkBuddy、且客户区尺寸和主界面页面
/// 完全对得上时才采纳——避免把设置页当成主窗口。采纳后写入缓存，后续最小化/
/// 托盘恢复直接用这个精确句柄，不再依赖尺寸排序。
#[cfg(windows)]
pub fn adopt_foreground_main(hint: Option<WindowSizeHint>) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    let Some(hint) = hint else {
        return false;
    };
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return false;
    }
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if !workbuddy_pids().contains(&pid) {
        return false;
    }
    if read_window_class(hwnd) != "Chrome_WidgetWin_1" {
        return false;
    }
    if !client_size_matches(hwnd, hint) {
        return false;
    }
    LAST_MAIN_HWND.store(hwnd as isize, std::sync::atomic::Ordering::Relaxed);
    crate::append_log(&format!("[focus] 从前台采纳主窗口 hwnd={hwnd:p}"));
    true
}

#[cfg(not(windows))]
pub fn adopt_foreground_main(_hint: Option<WindowSizeHint>) -> bool {
    false
}

#[cfg(not(windows))]
pub fn focus_workbuddy(_hint: Option<WindowSizeHint>) -> Result<(), CmdError> {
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

/// 结束一个进程（连同它的子进程）。
///
/// 用 PID 而不是 `taskkill /IM WorkBuddy.exe`：5.12 起真正在跑的是
/// `WorkBuddy-app.exe`，按旧进程名杀只会「成功退出」但一个进程都没关掉。
fn taskkill_pid(pid: u32) {
    let pid_arg = pid.to_string();
    let mut command = Command::new("taskkill");
    command
        .args(["/F", "/T", "/PID", &pid_arg])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let _ = command.status();
}

async fn wait_processes_gone(timeout: Duration) -> bool {
    let start = std::time::Instant::now();
    loop {
        if workbuddy_pids().is_empty() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// 关掉所有正在运行的 WorkBuddy，并等到进程真的退出。
///
/// 必须等进程退干净：旧实例还在时启动新实例，启动器会走单实例逻辑把参数转给
/// 旧实例然后自己退出，新端口永远起不来——表现就是「切换端口必须手动关掉
/// WorkBuddy 再点重启才连得上」。
pub async fn kill_workbuddy() -> Result<(), CmdError> {
    let mut pids = workbuddy_pids();
    if pids.is_empty() {
        return Ok(());
    }

    // 两轮：第一轮正常关，第二轮兜底追上刚重启/刚拉起的子进程
    for _ in 0..2 {
        for pid in &pids {
            taskkill_pid(*pid);
        }
        if wait_processes_gone(Duration::from_secs(KILL_WAIT_SECS)).await {
            crate::append_log(&format!("[restart] 已关闭 WorkBuddy：pids={pids:?}"));
            return Ok(());
        }
        pids = workbuddy_pids();
        if pids.is_empty() {
            return Ok(());
        }
    }

    Err(CmdError::new(
        "KILL_FAILED",
        format!(
            "关不掉正在运行的 WorkBuddy（进程 {} 还在）。如果是用管理员身份启动的，请手动关闭后再点「重启 WorkBuddy」。",
            pids.iter().map(|pid| pid.to_string()).collect::<Vec<_>>().join("、")
        ),
    ))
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

    crate::append_log(&format!("[restart] 用端口 {port} 重启 WorkBuddy：{exe}"));
    kill_workbuddy().await?;
    // 进程退出后再多给半秒，让调试端口和单实例锁彻底释放
    tokio::time::sleep(Duration::from_millis(500)).await;
    let pid = launch_workbuddy(&exe, port)?;
    let ok = wait_port(port, Duration::from_secs(LAUNCH_WAIT_SECS)).await;
    crate::append_log(&format!(
        "[restart] pid={pid} 端口 {port} {}",
        if ok { "已就绪" } else { "未就绪" }
    ));
    Ok((ok, port, pid))
}

#[cfg(test)]
mod process_tests {
    use super::is_main_process_name;

    #[test]
    fn recognizes_launcher_and_versioned_app() {
        for name in
            ["WorkBuddy.exe", "WorkBuddy", "WorkBuddy-app.exe", "workbuddy-app.exe", "WORKBUDDY-APP.EXE"]
        {
            assert!(is_main_process_name(name), "{name} 应该算 WorkBuddy 主程序");
        }
    }

    #[test]
    fn ignores_services_and_uninstaller() {
        for name in [
            "WorkBuddyUpdateService.exe",
            "Workbuddy Remote Service.exe",
            "Uninstall WorkBuddy.exe",
            "WorkBuddy-Expert-Lab.exe",
        ] {
            assert!(!is_main_process_name(name), "{name} 不该被当成 WorkBuddy 主程序");
        }
    }
}

#[cfg(all(test, windows))]
mod window_tests {
    use super::WindowCandidate;

    fn candidate(min_box: bool, visible: bool, hint_match: bool, area: i64) -> WindowCandidate {
        WindowCandidate {
            hwnd: std::ptr::null_mut(),
            title: "WorkBuddy".into(),
            title_match: true,
            is_widget: true,
            min_box,
            visible,
            hint_match,
            area,
        }
    }

    #[test]
    fn main_window_with_minimize_box_beats_larger_settings_window() {
        // 主窗口有最小化按钮；设置页按 close,maximize 创建，没有。
        let main = candidate(true, true, false, 1_000_000);
        let settings = candidate(false, true, false, 1_500_000);
        assert!(main.rank() > settings.rank());
    }

    #[test]
    fn area_breaks_tie_when_signals_match() {
        let main = candidate(true, true, false, 1_000_000);
        let other = candidate(true, true, false, 1_200_000);
        assert!(other.rank() > main.rank());
    }

    #[test]
    fn visible_main_beats_larger_hidden_office_window() {
        // 没有 CDP 尺寸提示时：可见的主窗口优先于更大的隐藏 office 窗口。
        let main = candidate(true, true, false, 1_000_000);
        let hidden_office = candidate(true, false, false, 1_500_000);
        assert!(main.rank() > hidden_office.rank());
    }

    #[test]
    fn hint_locks_hidden_main_window() {
        // 有 CDP 尺寸提示时：即使主窗口隐藏、且比隐藏 office 窗口小，也能锁住。
        let main = candidate(true, false, true, 1_000_000);
        let hidden_office = candidate(true, false, false, 1_500_000);
        assert!(main.rank() > hidden_office.rank());
    }
}
