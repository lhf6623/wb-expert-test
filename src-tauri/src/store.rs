// 记录与配置的持久化（对应原 server.mjs 的 runs.json / config.json 逻辑）。
use std::fs;
use std::path::Path;

use crate::models::{AppConfig, CmdError, Run};
use crate::state::AppState;

pub const RUNS_LIMIT: usize = 200;
pub const SHOTS_LIMIT: usize = 200;

fn err(context: &str, e: impl std::fmt::Display) -> CmdError {
    CmdError::internal(format!("{context}: {e}"))
}

/// 首次运行的默认配置：直接复用仓库根目录的 config.json，避免两份默认值
pub fn default_config() -> AppConfig {
    serde_json::from_str(include_str!("../../config.json")).unwrap_or_default()
}

pub fn read_config(state: &AppState) -> AppConfig {
    let mut config = fs::read_to_string(&state.config_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AppConfig>(&raw).ok())
        .unwrap_or_default();
    // 旧配置只有单个 expert：迁移成列表，后面所有逻辑都按列表处理
    if config.experts.is_empty() && !config.expert.trim().is_empty() {
        config.experts = vec![config.expert.trim().to_string()];
    }
    config
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), CmdError> {
    let body = serde_json::to_vec_pretty(value).map_err(|e| err("序列化失败", e))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body).map_err(|e| err("写入失败", e))?;
    if fs::rename(&tmp, path).is_err() {
        // Windows 上目标存在时 rename 可能失败，退化成覆盖写
        fs::write(path, serde_json::to_vec_pretty(value).map_err(|e| err("序列化失败", e))?)
            .map_err(|e| err("写入失败", e))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn write_config(state: &AppState, config: &AppConfig) -> Result<(), CmdError> {
    if let Some(parent) = state.config_path.parent() {
        fs::create_dir_all(parent).map_err(|e| err("创建目录失败", e))?;
    }
    write_json(&state.config_path, config)
}

/// 读历史记录；上次异常退出时残留的「运行中」标记为中断。
pub fn load_runs(path: &Path) -> Vec<Run> {
    let mut runs: Vec<Run> = fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    for run in runs.iter_mut() {
        if run.status == "running" {
            run.status = "error".into();
            if run.error.is_empty() {
                run.error = "服务重启，任务被中断".into();
            }
            run.step_text = "已中断".into();
            run.finished_at = run.finished_at.or(Some(now_ms()));
        }
    }
    runs
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn snapshot_runs(state: &AppState) -> Vec<Run> {
    state.runs.lock().map(|guard| guard.clone()).unwrap_or_default()
}

/// 就地改一条记录（只在内存里，必要时再 save_runs）
pub fn update_run(state: &AppState, id: &str, f: impl FnOnce(&mut Run)) {
    if let Ok(mut runs) = state.runs.lock() {
        if let Some(run) = runs.iter_mut().find(|run| run.id == id) {
            f(run);
        }
    }
}

/// 追加一条运行日志并落盘（日志只在步骤切换时写，频率很低）
pub fn append_log(state: &AppState, id: &str, line: impl Into<String>) {
    let line = line.into();
    update_run(state, id, |run| {
        let logs = run.logs.get_or_insert_with(Vec::new);
        logs.push(line);
        if logs.len() > 40 {
            let drop = logs.len() - 40;
            logs.drain(0..drop);
        }
    });
    let _ = save_runs(state);
}

/// 写盘 + 截断 + 清理孤儿截图
pub fn save_runs(state: &AppState) -> Result<(), CmdError> {
    let runs = {
        let mut guard = state.runs.lock().map_err(|_| CmdError::internal("记录锁被污染"))?;
        if guard.len() > RUNS_LIMIT {
            guard.truncate(RUNS_LIMIT);
        }
        guard.clone()
    };
    write_json(&state.runs_path, &runs)?;
    prune_shots(state, &runs);
    Ok(())
}

/// 删掉不在记录里的截图，再按数量上限从旧到新删
pub fn prune_shots(state: &AppState, runs: &[Run]) {
    let keep: std::collections::HashSet<String> = runs
        .iter()
        .filter(|run| !run.shot.is_empty())
        .filter_map(|run| {
            Path::new(&run.shot)
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .collect();

    let Ok(entries) = fs::read_dir(&state.shot_dir) else { return };
    let mut files: Vec<(String, std::time::SystemTime)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.to_lowercase().ends_with(".png") {
                return None;
            }
            let mtime = entry.metadata().ok()?.modified().ok()?;
            Some((name, mtime))
        })
        .collect();
    files.sort_by(|a, b| b.1.cmp(&a.1));

    let mut kept = 0usize;
    for (name, _) in files {
        let orphan = !keep.contains(&name);
        if orphan || kept >= SHOTS_LIMIT {
            let _ = fs::remove_file(state.shot_dir.join(&name));
            continue;
        }
        kept += 1;
    }
}
