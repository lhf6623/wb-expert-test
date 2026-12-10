// Tauri 命令层：替代原 server.mjs 的 HTTP API。
use std::sync::atomic::Ordering;

use serde::Serialize;
use tauri::{Manager, State};

use crate::models::{
    AppConfig, AppStateSnapshot, CmdError, ConfigPatch, EnvInfo, LicenseStatus, LoopInput, LoopState,
    ModelOption, RunTestInput,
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortTestResult {
    pub ok: bool,
    pub port: u16,
    pub browser: String,
    pub title: String,
    pub error: String,
    pub env: Option<EnvInfo>,
}

/// 测试某个端口上是不是 WorkBuddy 的调试端口；只有测试通过才写进配置。
#[tauri::command]
pub async fn test_port(state: State<'_, AppState>, port: u16) -> Result<PortTestResult, CmdError> {
    let inner = state.inner();
    if port == 0 {
        return Ok(PortTestResult {
            ok: false,
            port,
            browser: String::new(),
            title: String::new(),
            error: "端口号必须大于 0".into(),
            env: None,
        });
    }

    let client = reqwest::Client::builder()
        // 本机 127.0.0.1 必须直连：开了系统代理时不能让请求走代理，否则会超时/卡住
        .no_proxy()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .map_err(|e| CmdError::internal(format!("创建 HTTP 客户端失败：{e}")))?;
    let base = format!("http://127.0.0.1:{port}");

    let version = match async {
        let res = client.get(format!("{base}/json/version")).send().await?;
        let value: serde_json::Value = res.json().await?;
        Ok::<serde_json::Value, reqwest::Error>(value)
    }
    .await
    {
        Ok(value) => value,
        Err(err) => {
            let message = if err.is_timeout() {
                format!("端口 {port} 响应超时（3 秒）")
            } else if err.is_connect() {
                format!("端口 {port} 没有响应：WorkBuddy 不是用调试端口启动的")
            } else {
                format!("端口 {port} 不是 WorkBuddy 的调试端口：{err}")
            };
            return Ok(PortTestResult {
                ok: false,
                port,
                browser: String::new(),
                title: String::new(),
                error: message,
                env: None,
            });
        }
    };

    let browser = version
        .get("Browser")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut title = String::new();
    if let Ok(res) = client.get(format!("{base}/json/list")).send().await {
        if let Ok(list) = res.json::<Vec<serde_json::Value>>().await {
            let is_page = |t: &&serde_json::Value| t.get("type").and_then(|v| v.as_str()) == Some("page");
            let is_renderer = |t: &&serde_json::Value| {
                t.get("url")
                    .and_then(|v| v.as_str())
                    .map(|u| u.contains("renderer/index.html"))
                    .unwrap_or(false)
            };
            let page = list
                .iter()
                .find(|t| is_page(&t) && is_renderer(&t))
                .or_else(|| list.iter().find(|t| is_page(&t)));
            if let Some(page) = page {
                title = page
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
            }
        }
    }

    // 测试通过才落到配置里
    let mut config = crate::store::read_config(inner);
    config.cdp_port = port;
    crate::store::write_config(inner, &config)?;

    let env = crate::env::collect(inner).await;
    Ok(PortTestResult {
        ok: true,
        port,
        browser,
        title,
        error: String::new(),
        env: Some(env),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelsResult {
    pub ok: bool,
    pub current: String,
    pub models: Vec<ModelOption>,
    pub error: String,
}

async fn evaluate_text(client: &crate::cdp::Client, expression: &str) -> Result<String, CmdError> {
    let value = client
        .evaluate(expression)
        .await
        .map_err(|e| CmdError::internal(format!("页面脚本出错：{e}")))?;
    Ok(match value {
        serde_json::Value::String(text) => text,
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    })
}

/// 读 WorkBuddy 模型下拉里的模型清单（只读：要不要写进配置由前端决定）。
///
/// 会临时把下拉打开再关掉，所以正在跑测试时直接拒绝——
/// 菜单一开一关会抢走页面焦点，可能干扰正在填的输入框。
#[tauri::command]
pub async fn read_models(state: State<'_, AppState>) -> Result<ModelsResult, CmdError> {
    let inner = state.inner();
    if inner.busy.load(Ordering::SeqCst) {
        return Err(CmdError::new("BUSY", "正在跑测试，等这轮结束再读模型列表"));
    }

    let port = cdp_port(inner);
    let client = crate::cdp::Client::connect(port)
        .await
        .map_err(|e| CmdError::new("NEED_RESTART", format!("连不上 WorkBuddy 调试端口：{e}")))?;
    client
        .evaluate(crate::wb::HELPERS)
        .await
        .map_err(|e| CmdError::internal(format!("注入页面助手失败：{e}")))?;

    let current = evaluate_text(&client, "window.__wb.modelLabel()").await?;
    if current.is_empty() {
        return Ok(ModelsResult {
            ok: false,
            current,
            models: Vec::new(),
            error: "页面上没找到模型选择器：先把 WorkBuddy 切到有输入框的任务页".into(),
        });
    }

    let _ = client.evaluate("window.__wb.openModelMenu()").await;
    let mut items: Vec<crate::wb::ModelItem> = Vec::new();
    for _ in 0..12 {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        let raw = evaluate_text(&client, crate::wb::LIST_MODELS_JS).await?;
        items = serde_json::from_str(&raw).unwrap_or_default();
        if !items.is_empty() {
            break;
        }
    }
    let _ = client.evaluate("window.__wb.closeModelMenu()").await;

    let models: Vec<ModelOption> = items
        .into_iter()
        .filter(|item| !item.name.trim().is_empty())
        .map(|item| ModelOption {
            name: item.name.trim().to_string(),
            credits: item.credits.trim().to_string(),
            badge: item.badge.trim().to_string(),
        })
        .collect();

    if models.is_empty() {
        return Ok(ModelsResult {
            ok: false,
            current,
            models,
            error: "模型下拉没打开或列表是空的，稍后再试一次".into(),
        });
    }

    Ok(ModelsResult { ok: true, current, models, error: String::new() })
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
        // 每次轮询顺手推进授权里程表，并把状态带回前端
        license: crate::license::tick(inner),
    })
}

#[tauri::command]
pub async fn remove_run(state: State<'_, AppState>, id: String) -> Result<OkResult, CmdError> {
    let inner = state.inner();
    {
        let mut runs = inner.runs.lock().map_err(|_| CmdError::internal("记录锁被污染"))?;
        runs.retain(|run| run.id != id);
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
    if let Some(model) = patch.model {
        config.model = model.trim().to_string();
    }
    if let Some(models) = patch.models {
        config.models = models
            .into_iter()
            .filter_map(|item| {
                let name = item.name.trim().to_string();
                if name.is_empty() {
                    None
                } else {
                    Some(ModelOption {
                        name,
                        credits: item.credits.trim().to_string(),
                        badge: item.badge.trim().to_string(),
                    })
                }
            })
            .collect();
    }
    if let Some(exe) = patch.workbuddy_exe {
        config.workbuddy_exe = exe.trim().to_string();
    }
    if let Some(port) = patch.cdp_port {
        if port > 0 {
            config.cdp_port = port;
        }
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

    // 先连 CDP 拿主界面页面的内容区尺寸：WorkBuddy 多个窗口标题、类名都一样，
    // 这个尺寸配合 GetClientRect 才能把主窗口从里面精确锁出来。
    // 端口没开就拿不到提示，退回窗口结构特征排序。
    let client = crate::cdp::Client::connect(port).await.ok();
    // 尺寸提示只是「更准」，不能因为它让切窗口变慢：最多等 1.5 秒，
    // 超时就退回窗口结构特征排序。
    let hint = match &client {
        Some(client) => tokio::time::timeout(
            std::time::Duration::from_millis(1500),
            crate::env::window_hint(client),
        )
        .await
        .ok()
        .flatten(),
        None => None,
    };

    // 先让精确的主界面页面自己把窗口切到前台：Page.bringToFront 只作用于
    // 我们选中的那个 target，不靠窗口尺寸猜。用户点按钮时测试台在前台，
    // 先把前台权限转交给 WorkBuddy，避免被 Windows 前台锁拦下。
    let mut native_ok = false;
    let mut cdp_ok = false;
    if let Some(client) = &client {
        crate::env::allow_workbuddy_foreground();
        if client.bring_to_front().await.is_ok() {
            cdp_ok = true;
            native_ok = crate::env::adopt_foreground_main(hint);
        }
    }

    // 页面没变成前台（最小化 / 收进托盘 / 前台锁没放行）时，再走原生激活：
    // 有缓存句柄就用缓存，没有才退回尺寸提示排序。
    if !native_ok {
        native_ok = crate::env::focus_workbuddy(hint).is_ok();
        if let Some(client) = &client {
            if client.bring_to_front().await.is_ok() {
                cdp_ok = true;
            }
            let _ = crate::env::adopt_foreground_main(hint);
        }
    }

    if native_ok || cdp_ok {
        Ok(OkResult { ok: true })
    } else {
        Err(CmdError::new("NO_WINDOW", "没找到 WorkBuddy 窗口，确认它正在运行"))
    }
}

#[tauri::command]
pub async fn restart_workbuddy(
    state: State<'_, AppState>,
    port: Option<u16>,
) -> Result<RestartResult, CmdError> {
    let inner = state.inner();
    crate::license::ensure(inner)?;
    // 界面上刚填的端口优先：先落盘，再按它重启，避免「改了端口但重启还是旧端口」
    if let Some(port) = port {
        if port > 0 {
            let mut config = crate::store::read_config(inner);
            if config.cdp_port != port {
                config.cdp_port = port;
                crate::store::write_config(inner, &config)?;
            }
        }
    }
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
    // 授权不可用就不许起新批次（不让它继续烧额度）
    crate::license::ensure(inner)?;
    crate::automation::ensure_busy(inner)?;

    let config = crate::store::read_config(inner);
    let port = if config.cdp_port == 0 { crate::cdp::DEFAULT_PORT } else { config.cdp_port };
    let timeout_ms = if config.timeout_sec == 0 { 300_000 } else { config.timeout_sec * 1000 };
    // 本次指定的模型优先，其次用配置里选的那个；都空就沿用 WorkBuddy 当前模型
    let model = if input.model.trim().is_empty() {
        config.model.trim().to_string()
    } else {
        input.model.trim().to_string()
    };

    let batch_id = crate::automation::new_run_id();
    let total = experts.len() as u32;
    inner.abort.store(false, Ordering::SeqCst);

    let handle = app.clone();
    let batch = batch_id.clone();
    let names = experts.clone();
    let prompt_for_task = prompt.clone();
    let model_for_task = model.clone();
    tauri::async_runtime::spawn(async move {
        let app_state = handle.state::<AppState>();
        let state_inner = app_state.inner();
        let summary = crate::automation::execute_batch(
            state_inner,
            &names,
            &prompt_for_task,
            &model_for_task,
            port,
            timeout_ms,
            &batch,
            None,
        )
        .await;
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
    // 关闭循环永远允许；只有开启时才检查授权
    if input.enabled {
        let state = app.state::<AppState>();
        crate::license::ensure(state.inner())?;
    }
    let loop_state = crate::auto_loop::apply(&app, input);
    Ok(LoopResult { ok: true, r#loop: loop_state })
}

#[tauri::command]
pub async fn activate_license(
    state: State<'_, AppState>,
    code: String,
) -> Result<LicenseStatus, CmdError> {
    crate::license::activate(state.inner(), &code)
}

#[tauri::command]
pub async fn pick_license_file(
    state: State<'_, AppState>,
) -> Result<Option<LicenseStatus>, CmdError> {
    let picked = tokio::task::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("选择授权文件")
            .add_filter("授权文件", &["lic"])
            .pick_file()
    })
    .await
    .map_err(|e| CmdError::internal(format!("打开文件选择框失败：{e}")))?;

    let Some(path) = picked else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path).map_err(|e| {
        CmdError::new("LICENSE_INVALID", format!("读不了授权文件：{e}"))
    })?;
    Ok(Some(crate::license::activate(state.inner(), &text)?))
}
