// Tauri 命令层：替代原 server.mjs 的 HTTP API。
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::State;

use crate::models::{
    AppConfig, AppStateSnapshot, CmdError, ConfigPatch, EnvInfo, LoopInput, LoopState, RunTestInput,
};
use crate::state::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OkResult {
    pub ok: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigResult {
    pub ok: bool,
    pub config: AppConfig,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelResult {
    pub ok: bool,
    pub cancelled: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestartResult {
    pub ok: bool,
    pub port: u16,
    pub pid: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectResult {
    pub ok: bool,
    pub exe_path: String,
    pub source: String,
    pub env: EnvInfo,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopResult {
    pub ok: bool,
    pub r#loop: LoopState,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickResult {
    pub ok: bool,
    pub cancelled: bool,
    pub exe_path: String,
    pub env: Option<EnvInfo>,
}

fn cdp_port(state: &AppState) -> u16 {
    let config = crate::store::read_config(state);
    if config.cdp_port == 0 { crate::cdp::DEFAULT_PORT } else { config.cdp_port }
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> Result<AppStateSnapshot, CmdError> {
    let inner = state.inner();
    Ok(AppStateSnapshot {
        env: crate::env::collect(inner).await,
        experts: crate::experts::list_experts(),
        config: crate::store::read_config(inner),
        runs: crate::store::snapshot_runs(inner),
        busy: inner.busy.load(Ordering::SeqCst),
        r#loop: LoopState::default(),
        version: inner.version.clone(),
    })
}

#[tauri::command]
pub async fn remove_run(state: State<'_, AppState>, id: String) -> Result<OkResult, CmdError> {
    let inner = state.inner();
    let shot = {
        let mut runs = inner.runs.lock().map_err(|_| CmdError::internal("记录锁被污染"))?;
        runs.iter()
            .position(|run| run.id == id)
            .map(|index| runs.remove(index).shot)
    };
    if let Some(shot) = shot {
        if !shot.is_empty() {
            let name = std::path::Path::new(&shot)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !name.is_empty() {
                let _ = std::fs::remove_file(inner.shot_dir.join(name));
            }
        }
    }
    crate::store::save_runs(inner)?;
    Ok(OkResult { ok: true })
}

#[tauri::command]
pub async fn save_config(state: State<'_, AppState>, patch: ConfigPatch) -> Result<ConfigResult, CmdError> {
    let inner = state.inner();
    let mut config = crate::store::read_config(inner);
    if let Some(expert) = patch.expert {
        config.expert = expert;
    }
    if let Some(prompts) = patch.prompts {
        config.prompts = prompts
            .into_iter()
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect();
    }
    if let Some(exe) = patch.workbuddy_exe {
        config.workbuddy_exe = exe.trim().to_string();
    }
    crate::store::write_config(inner, &config)?;
    if let Ok(mut cache) = inner.exe_cache.lock() {
        *cache = None;
    }
    Ok(ConfigResult { ok: true, config })
}

#[tauri::command]
pub async fn detect_exe(state: State<'_, AppState>) -> Result<DetectResult, CmdError> {
    let inner = state.inner();
    let config = crate::store::read_config(inner);
    let (path, source) = crate::env::find_exe(inner, &config, true);
    let env = crate::env::collect(inner).await;
    Ok(DetectResult { ok: !path.is_empty(), exe_path: path, source, env })
}

#[tauri::command]
pub async fn pick_exe(state: State<'_, AppState>) -> Result<PickResult, CmdError> {
    let inner = state.inner();
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("请选择 WorkBuddy.exe")
            .add_filter("WorkBuddy", &["exe"])
            .pick_file()
    })
    .await
    .map_err(|e| CmdError::internal(format!("打开文件选择框失败：{e}")))?;

    let Some(path) = picked else {
        return Ok(PickResult { ok: false, cancelled: true, exe_path: String::new(), env: None });
    };

    let path = path.to_string_lossy().to_string();
    let mut config = crate::store::read_config(inner);
    config.workbuddy_exe = path.clone();
    crate::store::write_config(inner, &config)?;
    if let Ok(mut cache) = inner.exe_cache.lock() {
        *cache = None;
    }
    let env = crate::env::collect(inner).await;
    Ok(PickResult { ok: true, cancelled: false, exe_path: path, env: Some(env) })
}

#[tauri::command]
pub async fn reveal(state: State<'_, AppState>) -> Result<OkResult, CmdError> {
    let inner = state.inner();
    let port = cdp_port(inner);
    let client = crate::cdp::Client::connect(port)
        .await
        .map_err(|e| CmdError::new("CDP_FAILED", e))?;
    client
        .bring_to_front()
        .await
        .map_err(|e| CmdError::new("CDP_FAILED", e))?;
    Ok(OkResult { ok: true })
}

#[tauri::command]
pub async fn restart_workbuddy(state: State<'_, AppState>) -> Result<RestartResult, CmdError> {
    let inner = state.inner();
    let (ok, port, pid) = crate::env::restart(inner).await?;
    Ok(RestartResult { ok, port, pid })
}

// ---- 尚未移植到 Rust 的部分 ----

#[tauri::command]
pub async fn run_test(_state: State<'_, AppState>, _input: RunTestInput) -> Result<OkResult, CmdError> {
    Err(CmdError::new("NOT_READY", "自动化流程正在移植到 Rust，这一步还没接上"))
}

#[tauri::command]
pub async fn cancel(_state: State<'_, AppState>) -> Result<CancelResult, CmdError> {
    Ok(CancelResult { ok: true, cancelled: false })
}

#[tauri::command]
pub async fn set_loop(_state: State<'_, AppState>, _input: LoopInput) -> Result<LoopResult, CmdError> {
    Err(CmdError::new("NOT_READY", "自动循环正在移植到 Rust"))
}
