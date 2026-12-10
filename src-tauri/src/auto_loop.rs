// 自动循环：每一轮把配置的所有专家串行跑一遍，整批结束后再等间隔进入下一轮。
use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::automation::BatchSummary;
use crate::models::{LoopInput, LoopState};
use crate::state::AppState;
use crate::store;

pub struct LoopInner {
    pub enabled: bool,
    pub interval_sec: u64,
    pub experts: Vec<String>,
    pub prompt: String,
    /// 每轮要切到的模型；空 = 不切换
    pub model: String,
    pub count: u32,
    pub failures: u32,
    pub last_trigger_at: i64,
    pub next_run_at: i64,
    pub note: String,
    pub pending: bool,
    /// 每次重新排期都会 +1，旧定时器醒来发现 token 不匹配就自动作废
    pub token: u64,
}

impl Default for LoopInner {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_sec: 300,
            experts: Vec::new(),
            prompt: String::new(),
            model: String::new(),
            count: 0,
            failures: 0,
            last_trigger_at: 0,
            next_run_at: 0,
            note: "未开启".into(),
            pending: false,
            token: 0,
        }
    }
}

pub fn snapshot(state: &AppState) -> LoopState {
    let Ok(inner) = state.loop_state.lock() else {
        return LoopState::default();
    };
    LoopState {
        enabled: inner.enabled,
        mode: "interval".into(),
        interval_sec: inner.interval_sec,
        interval_min: std::cmp::max(1, ((inner.interval_sec as f64) / 60.0).round() as u64),
        count: inner.count,
        last_trigger_at: inner.last_trigger_at,
        next_run_at: inner.next_run_at,
        note: inner.note.clone(),
        waiting: inner.pending,
    }
}

/// 前端改间隔 / 开关 / 专家列表时调用
pub fn apply(app: &AppHandle, input: LoopInput) -> LoopState {
    let state = app.state::<AppState>();
    let was_enabled = {
        let mut inner = match state.loop_state.lock() {
            Ok(inner) => inner,
            Err(_) => return snapshot(&state),
        };
        let was_enabled = inner.enabled;

        if input.interval_min > 0 {
            inner.interval_sec = std::cmp::max(60, input.interval_min * 60);
        }
        let names = input.expert_list();
        if !names.is_empty() {
            inner.experts = names;
        }
        if !input.prompt.trim().is_empty() {
            inner.prompt = input.prompt.clone();
        }
        // 模型总是跟着界面上的选择走：选「不切换」时也要能清掉
        inner.model = input.model.trim().to_string();

        if !input.enabled {
            inner.enabled = false;
            inner.pending = false;
            inner.next_run_at = 0;
            inner.note = "已关闭".into();
            inner.token += 1;
        } else if !was_enabled {
            inner.enabled = true;
            inner.count = 0;
            inner.failures = 0;
            inner.next_run_at = 0;
            let mins = std::cmp::max(1, inner.interval_sec / 60);
            inner.note = format!("每 {mins} 分钟跑一轮（每轮 {} 个专家）", std::cmp::max(1, inner.experts.len()));
            inner.token += 1;
        } else {
            inner.token += 1;
        }
        was_enabled
    };

    let enabled = state.loop_state.lock().map(|inner| inner.enabled).unwrap_or(false);
    if !enabled {
        crate::sync_tray(app);
        return snapshot(&state);
    }

    if was_enabled {
        schedule_next(app, None);
    } else {
        trigger(app.clone(), "开启后先跑一轮");
    }
    crate::sync_tray(app);
    snapshot(&state)
}

/// 托盘菜单用：只切开关，专家 / 语句 / 间隔沿用当前状态。
/// （窗口收在托盘里时，顺手能停掉自动循环，不用先把窗口翻出来。）
pub fn set_enabled(app: &AppHandle, enabled: bool) {
    // 托盘开关不该动模型：把循环里当前的模型原样传回去
    let (interval_min, model) = app
        .state::<AppState>()
        .loop_state
        .lock()
        .map(|inner| (std::cmp::max(1, inner.interval_sec / 60), inner.model.clone()))
        .unwrap_or((5, String::new()));
    apply(
        app,
        LoopInput {
            enabled,
            interval_min,
            experts: Vec::new(),
            expert: String::new(),
            prompt: String::new(),
            model,
        },
    );
}

/// 授权不可用时强制停掉自动循环（定时器、托盘开关、看门狗都会走到这里）。
pub fn stop_for_license(app: &AppHandle, message: &str) {
    let state = app.state::<AppState>();
    let was_enabled = {
        let Ok(mut inner) = state.loop_state.lock() else { return };
        if !inner.enabled {
            return;
        }
        inner.enabled = false;
        inner.pending = false;
        inner.next_run_at = 0;
        inner.token += 1;
        inner.note = format!("授权不可用，自动循环已停止（{message}）");
        true
    };
    if was_enabled {
        crate::append_log("[license] 授权不可用，自动循环已停止");
        crate::sync_tray(app);
    }
}

/// 排下一轮（整批结束后才会调用）
pub fn schedule_next(app: &AppHandle, delay: Option<Duration>) {
    let state = app.state::<AppState>();
    let (token, wait) = {
        let Ok(mut inner) = state.loop_state.lock() else { return };
        let wait = delay.unwrap_or_else(|| Duration::from_secs(inner.interval_sec));
        inner.token += 1;
        inner.next_run_at = store::now_ms() + wait.as_millis() as i64;
        (inner.token, wait)
    };

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let state = handle.state::<AppState>();
        let still_valid = state
            .loop_state
            .lock()
            .map(|inner| inner.enabled && inner.token == token)
            .unwrap_or(false);
        if !still_valid {
            return;
        }
        trigger(handle.clone(), "定时");
    });
}

pub fn trigger(app: AppHandle, reason: &'static str) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();

        // 0) 授权不可用：停掉循环，别继续烧额度
        if let Err(error) = crate::license::ensure(&state) {
            stop_for_license(&app, &error.message);
            return;
        }

        // 1) 开关 / 是否正忙
        {
            let Ok(mut inner) = state.loop_state.lock() else { return };
            if !inner.enabled {
                return;
            }
            if state.busy.load(Ordering::SeqCst) {
                inner.pending = true;
                inner.note = "正在跑，等这次结束自动补一轮".into();
                return;
            }
        }

        // 2) 本轮的专家、语句与模型
        let (prompt, experts, model) = {
            let Ok(inner) = state.loop_state.lock() else { return };
            let prompt = inner.prompt.trim().to_string();
            let mut experts = inner.experts.clone();
            if experts.is_empty() {
                experts = store::read_config(&state).experts;
            }
            let model = inner.model.trim().to_string();
            (prompt, experts, model)
        };

        if prompt.is_empty() || experts.is_empty() {
            if let Ok(mut inner) = state.loop_state.lock() {
                inner.note = if experts.is_empty() {
                    "没有可测试的专家，自动循环暂停".into()
                } else {
                    "没有测试语句，自动循环暂停".into()
                };
            }
            crate::sync_tray(&app);
            return;
        }

        if let Err(error) = crate::automation::ensure_busy(&state) {
            if let Ok(mut inner) = state.loop_state.lock() {
                inner.pending = true;
                inner.note = error.message;
            }
            return;
        }

        let config = store::read_config(&state);
        let port = if config.cdp_port == 0 { crate::cdp::DEFAULT_PORT } else { config.cdp_port };
        let timeout_ms = if config.timeout_sec == 0 { 300_000 } else { config.timeout_sec * 1000 };
        let total = experts.len() as u32;
        let batch_id = crate::automation::new_run_id();

        // 轮次同时写进这一批的运行记录里，界面左侧不再显示「已跑 N 轮」这种临时数字
        let round = {
            let Ok(mut inner) = state.loop_state.lock() else { return };
            inner.pending = false;
            inner.count += 1;
            inner.last_trigger_at = store::now_ms();
            inner.next_run_at = 0;
            inner.note = format!("第 {} 轮（{} 个专家，{}）", inner.count, total, reason);
            inner.count
        };

        state.abort.store(false, Ordering::SeqCst);
        crate::sync_tray(&app);

        let handle = app.clone();
        let names = experts.clone();
        let prompt_for_task = prompt.clone();
        let model_for_task = model.clone();
        let batch = batch_id.clone();
        tauri::async_runtime::spawn(async move {
            let app_state = handle.state::<AppState>();
            let summary = crate::automation::execute_batch(
                app_state.inner(),
                &names,
                &prompt_for_task,
                &model_for_task,
                port,
                timeout_ms,
                &batch,
                Some((round, reason)),
            )
            .await;
            app_state.inner().busy.store(false, Ordering::SeqCst);
            app_state.inner().abort.store(false, Ordering::SeqCst);
            let _ = store::save_runs(app_state.inner());
            on_done(&handle, summary).await;
        });
    });
}

async fn on_done(app: &AppHandle, summary: BatchSummary) {
    let state = app.state::<AppState>();
    let plan = {
        let Ok(mut inner) = state.loop_state.lock() else { return };
        if !inner.enabled {
            None
        } else {
            if summary.aborted {
                inner.note = "已取消，自动循环继续待命".into();
            } else if summary.failed > 0 {
                inner.failures += 1;
                if inner.failures >= 3 {
                    inner.enabled = false;
                    inner.pending = false;
                    inner.next_run_at = 0;
                    inner.note = format!(
                        "连续 {} 轮有失败，自动循环已停止（{}）",
                        inner.failures, summary.last_error
                    );
                } else {
                    inner.note = format!(
                        "本轮 {}/{} 个专家成功（第 {} 次有失败）",
                        summary.total - summary.failed,
                        summary.total,
                        inner.failures
                    );
                }
            } else {
                inner.failures = 0;
                inner.note = format!("本轮 {} 个专家全部完成", summary.succeeded);
            }

            if !inner.enabled {
                None
            } else if inner.pending {
                inner.pending = false;
                Some(Duration::from_millis(1500))
            } else {
                Some(Duration::from_secs(inner.interval_sec))
            }
        }
    };

    if let Some(delay) = plan {
        schedule_next(app, Some(delay));
    }
    crate::sync_tray(app);
}
