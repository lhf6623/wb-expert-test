// 与前端 src/api/types.ts 对应的数据结构（camelCase）。
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub expert: String,
    pub prompt: String,
    #[serde(default)]
    pub auto: String,
    pub status: String,
    pub step: String,
    pub step_text: String,
    pub started_at: i64,
    pub finished_at: Option<i64>,
    #[serde(default)]
    pub answer: String,
    #[serde(default)]
    pub ms: i64,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub conversation: String,
    #[serde(default)]
    pub shot: String,
    #[serde(default)]
    pub stage: Option<String>,
    #[serde(default)]
    pub logs: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ExpertInfo {
    pub key: String,
    pub name: String,
    pub query: String,
    pub en: String,
    pub version: String,
    pub profession: String,
    pub description: String,
    pub agent: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProbeInfo {
    pub process: bool,
    pub via: String,
    pub conclusive: bool,
    pub errors: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct EnvInfo {
    pub cdp: bool,
    pub running: bool,
    pub port: u16,
    pub app_title: String,
    pub exe_path: String,
    pub exe_source: String,
    pub installed: bool,
    pub probe: Option<ProbeInfo>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoopState {
    pub enabled: bool,
    pub mode: String,
    pub interval_sec: u64,
    pub interval_min: u64,
    pub count: u32,
    pub last_trigger_at: i64,
    pub next_run_at: i64,
    pub note: String,
    pub waiting: bool,
}

impl Default for LoopState {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: "interval".into(),
            interval_sec: 300,
            interval_min: 5,
            count: 0,
            last_trigger_at: 0,
            next_run_at: 0,
            note: String::new(),
            waiting: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub expert: String,
    #[serde(default)]
    pub prompts: Vec<String>,
    #[serde(default)]
    pub workbuddy_exe: String,
    #[serde(default = "default_port")]
    pub cdp_port: u16,
    #[serde(default = "default_timeout")]
    pub timeout_sec: u64,
}

fn default_port() -> u16 {
    9333
}

fn default_timeout() -> u64 {
    300
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            expert: String::new(),
            prompts: Vec::new(),
            workbuddy_exe: String::new(),
            cdp_port: 9333,
            timeout_sec: 300,
        }
    }
}

/// 前端 save_config 的补丁：只带要改的字段
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConfigPatch {
    pub expert: Option<String>,
    pub prompts: Option<Vec<String>>,
    pub workbuddy_exe: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AppStateSnapshot {
    pub env: EnvInfo,
    pub experts: Vec<ExpertInfo>,
    pub config: AppConfig,
    pub runs: Vec<Run>,
    pub busy: bool,
    pub r#loop: LoopState,
    pub version: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RunTestInput {
    pub expert: String,
    pub prompt: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoopInput {
    pub enabled: bool,
    pub interval_min: u64,
    #[serde(default)]
    pub expert: String,
    #[serde(default)]
    pub prompt: String,
}

/// 命令错误：前端拿到 { code, message }
#[derive(Serialize, Clone, Debug)]
pub struct CmdError {
    pub code: String,
    pub message: String,
}

impl CmdError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("INTERNAL", message)
    }
}

impl std::fmt::Display for CmdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for CmdError {}
