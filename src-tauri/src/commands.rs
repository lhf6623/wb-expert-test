// Tauri 命令层：替代原 server.mjs 的 HTTP API。
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{Manager, State};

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
        r#loop: crate::auto_loop::snapshot(inner),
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
    if let Some(experts) = patch.experts {
        let cleaned: Vec<String> = experts
            .into_iter()
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .fold(Vec::new(), |mut acc, item| {
                if !acc.contains(&item) {
                    acc.push(item);
                }
                acc
            });
        // 同步旧的单值字段，否则 read_config 的兼容逻辑会把清空的专家又补回来
        config.expert = cleaned.first().cloned().unwrap_or_default();
        config.experts = cleaned;
    }
    if let Some(expert) = patch.expert {
        let expert = expert.trim().to_string();
        config.expert = expert.clone();
        // 旧前端只传单值时，同步到列表
        if config.experts.is_empty() && !expert.is_empty() {
            config.experts = vec![expert];
        }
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

    // 1) 原生窗口激活：不依赖调试端口，最小化也能还原
    let native_ok = crate::env::focus_workbuddy().is_ok();

    // 2) CDP 兜底：把渲染页也激活（端口没开就忽略）
    let mut cdp_ok = false;
    if let Ok(client) = crate::cdp::Client::connect(cdp_port(inner)).await {
        cdp_ok = client.bring_to_front().await.is_ok();
    }

    if native_ok || cdp_ok {
        Ok(OkResult { ok: true })
    } else {
        Err(CmdError::new("NO_WINDOW", "没找到 WorkBuddy 窗口，确认它正在运行"))
    }
}

#[tauri::command]
pub async fn restart_workbuddy(state: State<'_, AppState>) -> Result<RestartResult, CmdError> {
    let inner = state.inner();
    let (ok, port, pid) = crate::env::restart(inner).await?;
    Ok(RestartResult { ok, port, pid })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunBatchResult {
    pub batch_id: String,
    pub total: u32,
}

#[tauri::command]
pub async fn run_test(app: tauri::AppHandle, input: RunTestInput) -> Result<RunBatchResult, CmdError> {
    let experts = input.expert_list();
    let prompt = input.prompt.trim().to_string();
    if experts.is_empty() {
        return Err(CmdError::new("BAD_ARGS", "请先添加至少一个专家"));
    }
    if prompt.is_empty() {
        return Err(CmdError::new("BAD_ARGS", "测试语句为空"));
    }

    let state = app.state::<AppState>();
    let inner = state.inner();
    crate::automation::ensure_busy(inner)?;

    let config = crate::store::read_config(inner);
    let port = if config.cdp_port == 0 { crate::cdp::DEFAULT_PORT } else { config.cdp_port };
    let timeout_ms = if config.timeout_sec == 0 { 300_000 } else { config.timeout_sec * 1000 };

    let batch_id = crate::automation::new_run_id();
    let total = experts.len() as u32;
    inner.abort.store(false, Ordering::SeqCst);

    let handle = app.clone();
    let batch = batch_id.clone();
    let names = experts.clone();
    let prompt_for_task = prompt.clone();
    tauri::async_runtime::spawn(async move {
        let app_state = handle.state::<AppState>();
        let state_inner = app_state.inner();
        let summary =
            crate::automation::execute_batch(state_inner, &names, &prompt_for_task, port, timeout_ms, &batch).await;
        // 整批结束才释放 busy / 取消标记
        state_inner.busy.store(false, Ordering::SeqCst);
        state_inner.abort.store(false, Ordering::SeqCst);
        let _ = crate::store::save_runs(state_inner);
        let _ = summary;
    });

    Ok(RunBatchResult { batch_id, total })
}

#[tauri::command]
pub async fn cancel(state: State<'_, AppState>) -> Result<CancelResult, CmdError> {
    let inner = state.inner();
    if !inner.busy.load(Ordering::SeqCst) {
        return Ok(CancelResult { ok: true, cancelled: false });
    }
    inner.abort.store(true, Ordering::SeqCst);

    let running_id = inner
        .runs
        .lock()
        .ok()
        .and_then(|runs| runs.iter().find(|run| run.status == "running").map(|run| run.id.clone()));
    if let Some(id) = running_id {
        crate::store::update_run(inner, &id, |run| {
            run.step = "cancel".into();
            run.step_text = "正在取消…".into();
        });
        let _ = crate::store::save_runs(inner);
    }
    Ok(CancelResult { ok: true, cancelled: true })
}

#[tauri::command]
pub fn set_loop(app: tauri::AppHandle, input: LoopInput) -> Result<LoopResult, CmdError> {
    let loop_state = crate::auto_loop::apply(&app, input);
    Ok(LoopResult { ok: true, r#loop: loop_state })
}
