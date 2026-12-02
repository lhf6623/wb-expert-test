// 自动循环：按间隔触发测试，失败保护，运行中补跑（对应原 server.mjs 的 LOOP 逻辑）。
use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::models::{LoopInput, LoopState};
use crate::state::AppState;
use crate::store;

pub struct LoopInner {
    pub enabled: bool,
    pub interval_sec: u64,
    pub expert: String,
    pub prompt: String,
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
            expert: String::new(),
            prompt: String::new(),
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

/// 前端改间隔 / 开关时调用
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
        if !input.expert.trim().is_empty() {
            inner.expert = input.expert.trim().to_string();
        }
        if !input.prompt.trim().is_empty() {
            inner.prompt = input.prompt.clone();
        }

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
            inner.note = format!("每 {} 分钟跑一轮", std::cmp::max(1, inner.interval_sec / 60));
            inner.token += 1;
        } else {
            inner.token += 1;
        }
        was_enabled
    };

    let enabled = state.loop_state.lock().map(|inner| inner.enabled).unwrap_or(false);
    if !enabled {
        return snapshot(&state);
    }

    if was_enabled {
        schedule_next(app, None);
    } else {
        trigger(app.clone(), "开启后先跑一轮");
    }
    snapshot(&state)
}

/// 排下一轮：delay 为空时用配置的间隔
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

        let (prompt, expert) = {
            let Ok(mut inner) = state.loop_state.lock() else { return };
            if !inner.enabled {
                return;
            }
            if state.busy.load(Ordering::SeqCst) {
                inner.pending = true;
                inner.note = "正在跑，等这次结束自动补一轮".into();
                return;
            }
            let prompt = inner.prompt.trim().to_string();
            let expert = inner.expert.trim().to_string();
            if prompt.is_empty() {
                inner.note = "没有测试语句，自动循环暂停".into();
                return;
            }
            inner.pending = false;
            inner.count += 1;
            inner.last_trigger_at = store::now_ms();
            inner.next_run_at = 0;
            inner.note = format!("第 {} 轮（{}）", inner.count, reason);
            (prompt, expert)
        };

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

        let run = {
            let mut run = crate::automation::new_run(&expert, &prompt);
            run.auto = reason.to_string();
            run
        };
        if let Ok(mut runs) = state.runs.lock() {
            runs.insert(0, run.clone());
        }
        let _ = store::save_runs(&state);
        state.abort.store(false, Ordering::SeqCst);

        let run_id = run.id.clone();
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            let app_state = handle.state::<AppState>();
            let summary =
                crate::automation::execute(app_state.inner(), &run_id, port, &expert, &prompt, timeout_ms).await;
            on_done(&handle, summary).await;
        });
    });
}

async fn on_done(app: &AppHandle, summary: crate::automation::RunSummary) {
    let state = app.state::<AppState>();
    let plan = {
        let Ok(mut inner) = state.loop_state.lock() else { return };
        if !inner.enabled {
            return;
        }
        if summary.status == "error" {
            if summary.error.contains("取消") {
                inner.note = "已取消，自动循环继续待命".into();
            } else {
                inner.failures += 1;
                if inner.failures >= 3 {
                    inner.enabled = false;
                    inner.pending = false;
                    inner.next_run_at = 0;
                    inner.note = format!("连续 3 轮失败，自动循环已停止（{}）", summary.error);
                    return;
                }
                inner.note = format!("本轮失败（{}/3），稍后重试", inner.failures);
            }
        } else {
            inner.failures = 0;
        }

        if inner.pending {
            inner.pending = false;
            Some(Duration::from_millis(1500))
        } else {
            Some(Duration::from_secs(inner.interval_sec))
        }
    };

    if let Some(delay) = plan {
        schedule_next(app, Some(delay));
    }
}
