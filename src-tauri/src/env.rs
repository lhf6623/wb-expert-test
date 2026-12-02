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
