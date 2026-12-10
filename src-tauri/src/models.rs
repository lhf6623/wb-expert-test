// 与前端 src/api/types.ts 对应的数据结构（camelCase）。
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: String,
    pub expert: String,
    pub prompt: String,
    /// 这一轮实际用的模型；空 = 没指定，沿用了 WorkBuddy 当时显示的模型
    #[serde(default)]
    pub model: String,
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
    pub stage: Option<String>,
    #[serde(default)]
    pub logs: Option<Vec<String>>,
    /// 批次信息：一次「开始测试」跑多个专家时，同一批的记录共享 batchId
    #[serde(default)]
    pub batch_id: Option<String>,
    #[serde(default)]
    pub batch_index: Option<u32>,
    #[serde(default)]
    pub batch_total: Option<u32>,
    /// 自动循环触发的轮次（手动测试为 None）。
    /// 「已跑 N 轮」这类统计落在记录里，界面不再显示临时数字。
    #[serde(default)]
    pub loop_round: Option<u32>,
}

/// WorkBuddy 模型下拉里的一项。
/// name 是页面上显示的名字（也是切换时用来匹配的键），credits/badge 只做展示。
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelOption {
    pub name: String,
    /// 倍率文案，如 "0.15x" / "0.00x"
    #[serde(default)]
    pub credits: String,
    /// 角标文案，如 "限时免费" / "订阅优先" / "夜间折扣"
    #[serde(default)]
    pub badge: String,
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
    /// 多专家：按顺序逐个测试；为空时回退到单值 expert
    #[serde(default)]
    pub experts: Vec<String>,
    #[serde(default)]
    pub prompts: Vec<String>,
    /// 要切到的模型名；空 = 不切换，沿用 WorkBuddy 当前的模型
    #[serde(default)]
    pub model: String,
    /// 模型候选（「读取模型」会从 WorkBuddy 刷新这一份）
    #[serde(default)]
    pub models: Vec<ModelOption>,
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
            experts: Vec::new(),
            prompts: Vec::new(),
            model: String::new(),
            models: Vec::new(),
            workbuddy_exe: String::new(),
            cdp_port: 9333,
            timeout_sec: 300,
        }
    }
}

/// 前端 save_config 的补丁：只带要改的字段
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct ConfigPatch {
    pub expert: Option<String>,
    pub experts: Option<Vec<String>>,
    pub prompts: Option<Vec<String>>,
    pub model: Option<String>,
    pub models: Option<Vec<ModelOption>>,
    pub workbuddy_exe: Option<String>,
    /// 只改端口时用（配置图里输入的调试端口）
    pub cdp_port: Option<u16>,
}

/// 授权状态（离线签名 / 将来接服务器租约都走这个结构）。
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LicenseStatus {
    /// ok / trial / expiring / expired / invalid / missing / clock_error
    pub state: String,
    /// 剩余天数（向上取整；过期或无效为 0）
    pub days_left: i64,
    /// 到期时间（Unix 秒）
    pub expires_at: i64,
    /// 本机机器码，申请授权时发给作者
    pub machine_code: String,
    /// 授权给谁
    pub holder: String,
    pub plan: String,
    /// 直接展示给用户的文案
    pub message: String,
    /// offline（离线授权） / online（将来的服务器租约）
    pub source: String,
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
    pub license: LicenseStatus,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct RunTestInput {
    /// 要依次测试的专家（有序）
    #[serde(default)]
    pub experts: Vec<String>,
    /// 兼容旧前端/旧调用：只传一个专家名时也算一批
    #[serde(default)]
    pub expert: String,
    pub prompt: String,
    /// 要切到的模型；空 = 用配置里选的，再空就不切换
    #[serde(default)]
    pub model: String,
}

impl RunTestInput {
    /// 去空白、去重、保序
    pub fn expert_list(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for name in self.experts.iter().chain(std::iter::once(&self.expert)) {
            let name = name.trim();
            if !name.is_empty() && !out.iter().any(|existing| existing == name) {
                out.push(name.to_string());
            }
        }
        out
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoopInput {
    pub enabled: bool,
    pub interval_min: u64,
    #[serde(default)]
    pub experts: Vec<String>,
    #[serde(default)]
    pub expert: String,
    #[serde(default)]
    pub prompt: String,
    /// 要切到的模型；空 = 不切换。前端每次都会带上当前选择
    #[serde(default)]
    pub model: String,
}

impl LoopInput {
    pub fn expert_list(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for name in self.experts.iter().chain(std::iter::once(&self.expert)) {
            let name = name.trim();
            if !name.is_empty() && !out.iter().any(|existing| existing == name) {
                out.push(name.to_string());
            }
        }
        out
    }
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
