// 授权：Ed25519 签名的按天授权（离线）。机器码绑定、防时间回拨、续期不丢天数。
//
// 结构：
//   .lic 文件 / 授权码（WBL1.<payload>.<sig>）  ← 作者用私钥签发（license-gen）
//   程序内置公钥 → 验签 → 校验机器码 → 取所有有效授权里最晚的 exp
//
// 后续接服务器授权时：在 evaluate() 里把「在线租约的 exp」和本地 exp 取最大值，
// 把 LicenseStatus.source 换成 "online" 即可，前端和命令层不用动。

use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::models::{CmdError, LicenseStatus};
use crate::state::AppState;

/// 构建时写死的公钥（base64，32 字节）。私钥只在发码工具（`--features issuer`）里。
const PUBKEY_B64: &str = "sNgTaEIESVYoMjL1KnAepgCLxhH1burlGyW6bXxVt94=";

/// 没授权时先给几天试用：发版当天不至于全员锁死。
const TRIAL_DAYS: i64 = 1;
/// 剩余天数小于等于这个值就开始提示续期
const EXPIRING_DAYS: i64 = 7;
/// 系统时间比「见过的最晚时间」早这么多，就判定被回拨
const CLOCK_SKEW_SECS: i64 = 600;
/// 授权码前缀
const WIRE_PREFIX: &str = "WBL1";
/// 授权内容版本
pub const LICENSE_VERSION: u8 = 1;

/// 授权 payload：签名覆盖它的原始 JSON 字节（不依赖字段顺序）。
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Payload {
    /// 内容版本
    pub v: u8,
    /// 机器码；"*" 表示不绑机器（不推荐）
    pub mid: String,
    /// 授权给谁（只做展示与排查）
    #[serde(default)]
    pub name: String,
    /// 套餐标记，预留
    #[serde(default)]
    pub plan: String,
    /// 签发时间（Unix 秒）
    pub iat: i64,
    /// 到期时间（Unix 秒）
    pub exp: i64,
}

/// 落盘的 .lic 文件结构。
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LicenseFile {
    pub version: u8,
    /// base64(UTF-8 JSON 原始字节)，签名签的就是这段字节
    pub payload: String,
    /// base64(64 字节 Ed25519 签名)
    pub sig: String,
    /// 人类可读的摘要，程序不采信
    #[serde(default)]
    pub display: String,
}

/// 解析并验签后的授权；`wire` 是规范化后的授权码，便于存档与去重。
#[derive(Clone, Debug)]
pub struct Parsed {
    pub payload: Payload,
    pub wire: String,
}

/// 本地授权状态（落盘内容）。
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct StoreData {
    /// 所有已导入的授权码（续期码叠加，有效期取最大值）
    #[serde(default)]
    pub codes: Vec<String>,
    /// 见过的最晚时间：用来识别系统时间被回拨
    #[serde(default)]
    pub max_seen: i64,
    /// 首次运行时间：算试用期用
    #[serde(default)]
    pub first_seen: i64,
}

pub struct Store {
    pub path: PathBuf,
    pub data: StoreData,
    /// 已落盘的 max_seen，避免每次轮询都写文件
    persisted_seen: i64,
}

impl Store {
    /// 读本地授权：文件 + 注册表里程表取较大值；首次运行时写入试用起点。
    pub fn load(path: PathBuf) -> Self {
        let mut data = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<StoreData>(&raw).ok())
            .unwrap_or_default();
        let now = now_secs();
        if let Some((seen, first)) = registry_seen() {
            data.max_seen = data.max_seen.max(seen);
            if data.first_seen == 0 {
                data.first_seen = first;
            }
        }
        if data.first_seen == 0 {
            data.first_seen = now;
        }
        let persisted_seen = data.max_seen;
        let mut store = Store {
            path,
            data,
            persisted_seen,
        };
        let _ = store.persist();
        store
    }

    fn persist(&mut self) -> Result<(), CmdError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| CmdError::internal(format!("创建授权目录失败：{e}")))?;
        }
        let body = serde_json::to_vec_pretty(&self.data)
            .map_err(|e| CmdError::internal(format!("授权状态序列化失败：{e}")))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, &body).map_err(|e| CmdError::internal(format!("写入授权状态失败：{e}")))?;
        if fs::rename(&tmp, &self.path).is_err() {
            fs::write(&self.path, &body)
                .map_err(|e| CmdError::internal(format!("写入授权状态失败：{e}")))?;
            let _ = fs::remove_file(&tmp);
        }
        self.persisted_seen = self.data.max_seen;
        write_registry_seen(self.data.max_seen, self.data.first_seen);
        Ok(())
    }

    /// 按当前时间计算授权状态；顺手推进里程表（只在内存里，落盘由 tick 负责）。
    fn evaluate(&mut self, now: i64) -> LicenseStatus {
        let machine = machine_code();
        if now > self.data.max_seen {
            self.data.max_seen = now;
        }
        self.evaluate_with(PUBKEY_B64, &machine, now)
    }

    /// 测试用：公钥 / 机器码 / 时间都由外部传入，不碰注册表。
    fn evaluate_with(&mut self, pubkey_b64: &str, machine: &str, now: i64) -> LicenseStatus {
        let best = best_license(&self.data.codes, pubkey_b64, machine);

        // 只有当「回拨会让一份已经过期的授权重新生效」时才硬锁：
        // 平时把误调快的系统时间改回来（时钟校正）不该被拦。
        let clock_back = now + CLOCK_SKEW_SECS < self.data.max_seen;
        if clock_back {
            if let Some(payload) = &best.payload {
                if self.data.max_seen >= payload.exp && now < payload.exp {
                    return make_status(
                        "clock_error",
                        now,
                        best.exp,
                        best.payload.as_ref(),
                        "检测到系统时间被回拨，授权已暂停。请校正 Windows 时间后重试。",
                    );
                }
            }
        }

        if let Some(payload) = best.payload {
            let exp = payload.exp;
            if exp <= now {
                let message = format!("授权已过期（{} 到期），请联系作者续期", fmt_date(exp));
                return make_status("expired", now, exp, Some(&payload), &message);
            }
            let days = days_left(exp, now);
            if days <= EXPIRING_DAYS {
                let message = format!("授权剩余 {days} 天，请及时续期");
                return make_status("expiring", now, exp, Some(&payload), &message);
            }
            let message = format!("授权剩余 {days} 天（至 {}）", fmt_date(exp));
            return make_status("ok", now, exp, Some(&payload), &message);
        }

        if !best.has_any {
            // 从没导入过授权：走试用期
            let trial_exp = self.data.first_seen + TRIAL_DAYS * 86_400;
            if TRIAL_DAYS > 0 && now < trial_exp {
                let days = days_left(trial_exp, now);
                let message = format!("试用剩余 {days} 天，到期后请导入授权文件");
                return make_status("trial", now, trial_exp, None, &message);
            }
            return make_status("missing", now, 0, None, "尚未授权，请导入授权文件");
        }

        let reason = if best.invalid_reason.is_empty() {
            "授权内容无效".to_string()
        } else {
            best.invalid_reason
        };
        make_status("invalid", now, 0, None, &format!("授权无效：{reason}"))
    }
}

struct Best {
    payload: Option<Payload>,
    exp: i64,
    invalid_reason: String,
    has_any: bool,
}

/// 在所有已导入的授权里挑出「验签通过、机器码匹配、有效期正常」且到期最晚的那一个。
fn best_license(codes: &[String], pubkey_b64: &str, machine: &str) -> Best {
    let mut out = Best {
        payload: None,
        exp: 0,
        invalid_reason: String::new(),
        has_any: !codes.is_empty(),
    };
    for code in codes {
        match parse_with_key(pubkey_b64, code) {
            Ok(parsed) => {
                if !machine_matches(&parsed.payload.mid, machine) {
                    out.invalid_reason = "授权与本机不匹配".into();
                    continue;
                }
                if parsed.payload.exp <= parsed.payload.iat {
                    out.invalid_reason = "授权有效期设置异常".into();
                    continue;
                }
                if out
                    .payload
                    .as_ref()
                    .map_or(true, |best| parsed.payload.exp > best.exp)
                {
                    out.exp = parsed.payload.exp;
                    out.payload = Some(parsed.payload);
                }
            }
            Err(error) => {
                if !error.message.is_empty() {
                    out.invalid_reason = error.message;
                }
            }
        }
    }
    out
}

fn make_status(
    state: &str,
    now: i64,
    exp: i64,
    payload: Option<&Payload>,
    message: &str,
) -> LicenseStatus {
    LicenseStatus {
        state: state.to_string(),
        days_left: if exp > now { days_left(exp, now) } else { 0 },
        expires_at: exp,
        machine_code: machine_code(),
        holder: payload.map(|p| p.name.clone()).unwrap_or_default(),
        plan: payload.map(|p| p.plan.clone()).unwrap_or_default(),
        message: message.to_string(),
        source: "offline".into(),
    }
}

/// 「能用」的授权状态：前端与后端共用这套判定。
pub fn is_usable(state: &str) -> bool {
    matches!(state, "ok" | "trial" | "expiring")
}

// ---------------------------------------------------------------------------
// 对外入口
// ---------------------------------------------------------------------------

/// 读当前授权状态（不落盘，只推进内存里程表）。
pub fn status(state: &AppState) -> LicenseStatus {
    let now = now_secs();
    match state.license.lock() {
        Ok(mut store) => store.evaluate(now),
        Err(_) => unavailable_status(),
    }
}

/// 启动 / 定时器调用：推进里程表并定期落盘。
pub fn tick(state: &AppState) -> LicenseStatus {
    let now = now_secs();
    let Ok(mut store) = state.license.lock() else {
        return unavailable_status();
    };
    let status = store.evaluate(now);
    if store.data.max_seen - store.persisted_seen >= 300 {
        let _ = store.persist();
    }
    status
}

/// 命令入口用：不可用时返回 LICENSE_REQUIRED，前端据此弹激活窗。
pub fn ensure(state: &AppState) -> Result<LicenseStatus, CmdError> {
    let status = status(state);
    if is_usable(&status.state) {
        Ok(status)
    } else {
        Err(CmdError::new("LICENSE_REQUIRED", status.message))
    }
}

/// 导入一份授权（粘贴的授权码或 .lic 文件内容）。
pub fn activate(state: &AppState, raw: &str) -> Result<LicenseStatus, CmdError> {
    let parsed = parse_code(raw)?;
    let machine = machine_code();
    validate_for_machine(&parsed.payload, &machine)?;

    let now = now_secs();
    let mut store = state
        .license
        .lock()
        .map_err(|_| CmdError::internal("授权状态锁被污染"))?;
    let duplicate = store.data.codes.iter().any(|code| {
        parse_code(code)
            .map(|existing| existing.payload == parsed.payload)
            .unwrap_or(false)
    });
    if !duplicate {
        store.data.codes.push(parsed.wire);
    }
    if now > store.data.max_seen {
        store.data.max_seen = now;
    }
    store.persist()?;
    Ok(store.evaluate(now))
}

/// 授权是否适用于这台机器（同一条规则也给测试用）。
fn validate_for_machine(payload: &Payload, machine: &str) -> Result<(), CmdError> {
    if !machine_matches(&payload.mid, machine) {
        return Err(CmdError::new(
            "LICENSE_MACHINE",
            format!(
                "这份授权绑定的机器码是 {}，与本机（{machine}）不一致。请把本机机器码发给作者重新签发。",
                payload.mid
            ),
        ));
    }
    if payload.exp <= payload.iat {
        return Err(CmdError::new(
            "LICENSE_INVALID",
            "授权有效期设置异常，请联系作者重新签发",
        ));
    }
    Ok(())
}

/// exe 同目录的 .lic：便携版放一份就自动导入。
pub fn import_sidecar(state: &AppState) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    for name in ["wb-expert-lab.lic", "WorkBuddy-Expert-Lab.lic"] {
        let path = dir.join(name);
        if !path.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        match activate(state, &text) {
            Ok(status) => crate::append_log(&format!(
                "[license] 已导入同目录授权：{}（{}）",
                path.display(),
                status.state
            )),
            Err(error) => crate::append_log(&format!(
                "[license] 同目录授权导入失败：{}：{}",
                path.display(),
                error.message
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// 解析与验签
// ---------------------------------------------------------------------------

fn unavailable_status() -> LicenseStatus {
    LicenseStatus {
        state: "invalid".into(),
        days_left: 0,
        expires_at: 0,
        machine_code: String::new(),
        holder: String::new(),
        plan: String::new(),
        message: "授权状态读取失败，请重启应用".into(),
        source: "offline".into(),
    }
}

fn invalid(message: impl Into<String>) -> CmdError {
    CmdError::new("LICENSE_INVALID", message)
}

/// 解析授权码（内置公钥）。
pub fn parse_code(raw: &str) -> Result<Parsed, CmdError> {
    parse_with_key(PUBKEY_B64, raw)
}

/// 解析授权码：既支持 `WBL1.<payload>.<sig>`，也支持 .lic 文件的 JSON 原文。
pub fn parse_with_key(pubkey_b64: &str, raw: &str) -> Result<Parsed, CmdError> {
    let text = raw.trim();
    if text.is_empty() {
        return Err(invalid("授权内容为空"));
    }
    if text.starts_with('{') {
        let file: LicenseFile =
            serde_json::from_str(text).map_err(|_| invalid("授权文件格式不对"))?;
        let payload_bytes = STANDARD
            .decode(file.payload.trim())
            .map_err(|_| invalid("授权内容损坏"))?;
        let sig_bytes = STANDARD
            .decode(file.sig.trim())
            .map_err(|_| invalid("授权签名损坏"))?;
        return parse_payload_bytes(pubkey_b64, &payload_bytes, &sig_bytes);
    }
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let mut parts = compact.split('.');
    let prefix = parts.next().unwrap_or_default();
    if !prefix.eq_ignore_ascii_case(WIRE_PREFIX) {
        return Err(invalid("授权码格式不对（应以 WBL1. 开头）"));
    }
    let payload = parts.next().ok_or_else(|| invalid("授权码不完整"))?;
    let sig = parts.next().ok_or_else(|| invalid("授权码不完整"))?;
    if parts.next().is_some() {
        return Err(invalid("授权码格式不对"));
    }
    let payload_bytes = decode_url(payload)?;
    let sig_bytes = decode_url(sig)?;
    parse_payload_bytes(pubkey_b64, &payload_bytes, &sig_bytes)
}

fn parse_payload_bytes(
    pubkey_b64: &str,
    payload_bytes: &[u8],
    sig_bytes: &[u8],
) -> Result<Parsed, CmdError> {
    verify_signature(pubkey_b64, payload_bytes, sig_bytes)?;
    let payload: Payload =
        serde_json::from_slice(payload_bytes).map_err(|_| invalid("授权内容无法解析"))?;
    if payload.v > LICENSE_VERSION {
        return Err(invalid("授权是新版本签发的，请升级应用"));
    }
    Ok(Parsed {
        wire: encode_wire(payload_bytes, sig_bytes),
        payload,
    })
}

fn verify_signature(
    pubkey_b64: &str,
    payload_bytes: &[u8],
    sig_bytes: &[u8],
) -> Result<(), CmdError> {
    let key_bytes = STANDARD
        .decode(pubkey_b64.trim())
        .map_err(|_| CmdError::internal("内置公钥损坏"))?;
    let key_array: [u8; 32] = key_bytes
        .as_slice()
        .try_into()
        .map_err(|_| CmdError::internal("内置公钥长度不对"))?;
    let key =
        VerifyingKey::from_bytes(&key_array).map_err(|_| CmdError::internal("内置公钥无效"))?;
    let sig = Signature::from_slice(sig_bytes).map_err(|_| invalid("授权签名长度不对"))?;
    key.verify(payload_bytes, &sig)
        .map_err(|_| invalid("签名校验失败（授权文件被改过或来源不可信）"))
}

fn encode_wire(payload_bytes: &[u8], sig_bytes: &[u8]) -> String {
    format!(
        "{WIRE_PREFIX}.{}.{}",
        URL_SAFE_NO_PAD.encode(payload_bytes),
        URL_SAFE_NO_PAD.encode(sig_bytes)
    )
}

/// 解码 base64url（容忍标准 base64 的 +/ 和尾部 =）。
fn decode_url(text: &str) -> Result<Vec<u8>, CmdError> {
    let normalized: String = text
        .trim()
        .trim_end_matches('=')
        .chars()
        .map(|c| match c {
            '+' => '-',
            '/' => '_',
            other => other,
        })
        .collect();
    URL_SAFE_NO_PAD
        .decode(normalized.as_bytes())
        .map_err(|_| invalid("授权码内容损坏"))
}

// ---------------------------------------------------------------------------
// 机器码
// ---------------------------------------------------------------------------

static MACHINE_CODE: OnceLock<String> = OnceLock::new();

/// 本机机器码：MachineGuid + CPU 型号 → SHA-256 → Crockford Base32，16 位 4 组。
pub fn machine_code() -> String {
    MACHINE_CODE
        .get_or_init(|| {
            let mut hasher = Sha256::new();
            hasher.update(b"wb-expert-lab/license/v1|");
            hasher.update(machine_guid().as_bytes());
            hasher.update(b"|");
            hasher.update(cpu_brand().as_bytes());
            let digest = hasher.finalize();
            let mut head = [0u8; 10];
            head.copy_from_slice(&digest[..10]);
            group_code(&base32(&head))
        })
        .clone()
}

fn group_code(code: &str) -> String {
    if code.len() != 16 {
        return code.to_string();
    }
    format!(
        "{}-{}-{}-{}",
        &code[0..4],
        &code[4..8],
        &code[8..12],
        &code[12..16]
    )
}

fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut out = String::new();
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &byte in bytes {
        buffer = (buffer << 8) | byte as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buffer >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buffer << (5 - bits)) & 0x1f) as usize] as char);
    }
    out
}

/// 机器码比较：忽略大小写、连字符和空格。
pub fn machine_matches(expected: &str, actual: &str) -> bool {
    if expected.trim() == "*" {
        return true;
    }
    let clean = |text: &str| -> String {
        text.chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect()
    };
    !expected.trim().is_empty() && clean(expected) == clean(actual)
}

#[cfg(windows)]
fn machine_guid() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;

    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\Microsoft\Cryptography")
        .and_then(|key| key.get_value::<String, _>("MachineGuid"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(fallback_machine_id)
}

#[cfg(not(windows))]
fn machine_guid() -> String {
    fallback_machine_id()
}

fn fallback_machine_id() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "unknown-host".into())
}

fn cpu_brand() -> String {
    let system = sysinfo::System::new_all();
    system
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_string())
        .unwrap_or_default()
}

#[cfg(windows)]
fn registry_seen() -> Option<(i64, i64)> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\cn.wbtest.expertlab")
        .ok()?;
    let max: u64 = key.get_value("license_max_seen").ok()?;
    let first: u64 = key.get_value("license_first_seen").unwrap_or(0);
    Some((max as i64, first as i64))
}

#[cfg(not(windows))]
fn registry_seen() -> Option<(i64, i64)> {
    None
}

#[cfg(windows)]
fn write_registry_seen(max_seen: i64, first_seen: i64) {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let Ok((key, _)) =
        RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\cn.wbtest.expertlab")
    else {
        return;
    };
    // 里程表只增不减：万一文件被删，注册表这份还能兜住
    let existing: u64 = key.get_value("license_max_seen").unwrap_or(0);
    let max = (max_seen.max(0) as u64).max(existing);
    let _ = key.set_value("license_max_seen", &max);
    let _ = key.set_value("license_first_seen", &(first_seen.max(0) as u64));
}

#[cfg(not(windows))]
fn write_registry_seen(_max_seen: i64, _first_seen: i64) {}

// ---------------------------------------------------------------------------
// 时间与展示
// ---------------------------------------------------------------------------

pub fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn days_left(exp: i64, now: i64) -> i64 {
    if exp <= now {
        0
    } else {
        (exp - now + 86_399) / 86_400
    }
}

/// Unix 秒 → YYYY-MM-DD（UTC，只用于展示）。
pub fn fmt_date(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    format!("{year:04}-{month:02}-{day:02}")
}

// ---------------------------------------------------------------------------
// 发码（只在 `--features issuer` 下编译，不随安装包发布）
// ---------------------------------------------------------------------------

#[cfg(feature = "issuer")]
pub mod issuer {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    pub const KEY_ENV: &str = "WB_ISSUER_KEY";

    pub fn default_key_path() -> PathBuf {
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("."));
        home.join(".wb-license").join("issuer.key")
    }

    pub fn key_path_from_env() -> Option<PathBuf> {
        std::env::var(KEY_ENV)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
    }

    pub fn generate_seed() -> [u8; 32] {
        let mut seed = [0u8; 32];
        getrandom::getrandom(&mut seed).expect("系统随机数不可用");
        seed
    }

    pub fn load_key(path: &std::path::Path) -> Result<SigningKey, String> {
        let raw =
            fs::read_to_string(path).map_err(|e| format!("读不到私钥 {}：{e}", path.display()))?;
        let bytes = STANDARD
            .decode(raw.trim())
            .map_err(|_| "私钥不是合法的 base64".to_string())?;
        let seed: [u8; 32] = bytes
            .try_into()
            .map_err(|_| "私钥长度不对（应为 32 字节）".to_string())?;
        Ok(SigningKey::from_bytes(&seed))
    }

    pub fn save_key(path: &std::path::Path, seed: &[u8; 32]) -> Result<(), String> {
        use std::io::Write as _;

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| format!("无法创建私钥 {}（已存在？）：{e}", path.display()))?;
        writeln!(file, "{}", STANDARD.encode(seed)).map_err(|e| format!("写私钥失败：{e}"))?;
        Ok(())
    }

    pub fn pubkey_b64(key: &SigningKey) -> String {
        STANDARD.encode(key.verifying_key().to_bytes())
    }

    /// 生成一个 payload（days 天，从现在开始算）。
    pub fn build_payload(mid: &str, name: &str, plan: &str, days: i64) -> Payload {
        let iat = now_secs();
        Payload {
            v: LICENSE_VERSION,
            mid: normalize_machine_arg(mid),
            name: name.trim().to_string(),
            plan: plan.trim().to_string(),
            iat,
            exp: iat + days * 86_400,
        }
    }

    /// 签发：返回 (授权码, .lic 文件内容)。
    pub fn issue(key: &SigningKey, payload: &Payload) -> Result<(String, String), String> {
        let payload_bytes =
            serde_json::to_vec(payload).map_err(|e| format!("序列化 payload 失败：{e}"))?;
        let signature = key.sign(&payload_bytes);
        let wire = encode_wire(&payload_bytes, &signature.to_bytes());
        let file = LicenseFile {
            version: LICENSE_VERSION,
            payload: STANDARD.encode(&payload_bytes),
            sig: STANDARD.encode(signature.to_bytes()),
            display: format!(
                "{} · {} · {} ~ {}",
                if payload.name.is_empty() {
                    "未署名"
                } else {
                    &payload.name
                },
                if payload.plan.is_empty() {
                    "standard"
                } else {
                    &payload.plan
                },
                fmt_date(payload.iat),
                fmt_date(payload.exp)
            ),
        };
        let text = serde_json::to_string_pretty(&file).map_err(|e| format!("序列化失败：{e}"))?;
        Ok((wire, text))
    }

    /// 用给定公钥验签并解析（发码工具的 check 用，避免依赖内置公钥）。
    pub fn parse_with_pubkey(pubkey_b64: &str, raw: &str) -> Result<Parsed, CmdError> {
        parse_with_key(pubkey_b64, raw)
    }

    fn normalize_machine_arg(mid: &str) -> String {
        let clean: String = mid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_uppercase())
            .collect();
        if clean.len() == 16 {
            group_code(&clean)
        } else {
            mid.trim().to_string()
        }
    }
}

// ---------------------------------------------------------------------------
// 测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with(codes: Vec<String>, first_seen: i64, max_seen: i64) -> Store {
        Store {
            path: std::env::temp_dir().join("wblic-test-does-not-exist.json"),
            data: StoreData {
                codes,
                max_seen,
                first_seen,
            },
            persisted_seen: 0,
        }
    }

    #[test]
    fn machine_code_is_grouped_16_chars() {
        let code = machine_code();
        assert_eq!(code.len(), 19, "16 位 + 3 个连字符，实际：{code}");
        let parts: Vec<&str> = code.split('-').collect();
        assert_eq!(parts.len(), 4);
        for part in parts {
            assert_eq!(part.len(), 4);
            assert!(part
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
        }
    }

    #[test]
    fn machine_matches_ignores_case_and_separators() {
        assert!(machine_matches("k3m9-7qxa-2bvt-8nhd", "K3M97QXA2BVT8NHD"));
        assert!(machine_matches("*", "anything"));
        assert!(!machine_matches(
            "K3M9-7QXA-2BVT-8NHD",
            "K3M9-7QXA-2BVT-8NHE"
        ));
        assert!(!machine_matches("", ""));
    }

    #[test]
    fn days_left_rounds_up() {
        assert_eq!(days_left(1000, 1000), 0);
        assert_eq!(days_left(1001, 1000), 1);
        assert_eq!(days_left(1000 + 86_400, 1000), 1);
        assert_eq!(days_left(1000 + 86_401, 1000), 2);
    }

    #[test]
    fn fmt_date_matches_known_dates() {
        assert_eq!(fmt_date(0), "1970-01-01");
        assert_eq!(fmt_date(86_399), "1970-01-01");
        assert_eq!(fmt_date(86_400), "1970-01-02");
        assert_eq!(fmt_date(1_796_860_800), "2026-12-10");
    }

    #[test]
    fn evaluate_covers_trial_and_missing() {
        let now = 1_800_000_000;
        let machine = machine_code();

        // 试用期 1 天：1 小时前首启，还剩 1 天
        let mut store = store_with(Vec::new(), now - 3_600, 0);
        let status = store.evaluate_with(PUBKEY_B64, &machine, now);
        assert_eq!(status.state, "trial");
        assert_eq!(status.days_left, 1);

        let mut store = store_with(Vec::new(), now - TRIAL_DAYS * 86_400 - 1, 0);
        assert_eq!(
            store.evaluate_with(PUBKEY_B64, &machine, now).state,
            "missing"
        );

        // 把误调快的时钟改回来（还在试用期内）不该被当成回拨
        let mut store = store_with(Vec::new(), now - 3_600, now + 3_600);
        assert_eq!(
            store.evaluate_with(PUBKEY_B64, &machine, now).state,
            "trial"
        );
    }

    #[test]
    fn evaluate_rejects_garbage_codes() {
        let now = 1_800_000_000;
        let machine = machine_code();
        let mut store = store_with(vec!["这不是授权".into()], now - 86_400, 0);
        let status = store.evaluate_with(PUBKEY_B64, &machine, now);
        assert_eq!(status.state, "invalid");
        assert!(status.message.contains("授权无效"));
    }

    #[test]
    fn validate_for_machine_checks_binding() {
        let payload = Payload {
            v: LICENSE_VERSION,
            mid: "K3M9-7QXA-2BVT-8NHD".into(),
            name: "张三".into(),
            plan: "pro".into(),
            iat: 1_800_000_000,
            exp: 1_802_592_000,
        };
        assert!(validate_for_machine(&payload, "k3m97qxa2bvt8nhd").is_ok());
        assert_eq!(
            validate_for_machine(&payload, "AAAA-BBBB-CCCC-DDDD")
                .unwrap_err()
                .code,
            "LICENSE_MACHINE"
        );

        let broken = Payload {
            exp: payload.iat,
            ..payload
        };
        assert_eq!(
            validate_for_machine(&broken, "K3M9-7QXA-2BVT-8NHD")
                .unwrap_err()
                .code,
            "LICENSE_INVALID"
        );
    }

    #[cfg(feature = "issuer")]
    #[test]
    fn signed_license_roundtrip_and_states() {
        use ed25519_dalek::SigningKey;

        let key = SigningKey::from_bytes(&[5u8; 32]);
        let pubkey = issuer::pubkey_b64(&key);
        let machine = machine_code();
        let now = 1_800_000_000;

        for (days, expected) in [(30, "ok"), (5, "expiring"), (-2, "expired")] {
            let exp = now + days * 86_400;
            let payload = Payload {
                v: LICENSE_VERSION,
                mid: machine.clone(),
                name: "测试".into(),
                plan: "pro".into(),
                iat: exp - 30 * 86_400,
                exp,
            };
            let (wire, file) = issuer::issue(&key, &payload).unwrap();

            let parsed = issuer::parse_with_pubkey(&pubkey, &wire).unwrap();
            assert_eq!(parsed.payload, payload);
            let parsed_file = issuer::parse_with_pubkey(&pubkey, &file).unwrap();
            assert_eq!(parsed_file.payload, payload);

            let mut store = store_with(vec![wire], now - 10 * 86_400, 0);
            let status = store.evaluate_with(&pubkey, &machine, now);
            assert_eq!(status.state, expected, "days={days}");
            assert_eq!(status.holder, "测试");
        }
    }

    #[cfg(feature = "issuer")]
    #[test]
    fn clock_rollback_blocks_reactivated_expired_license() {
        use ed25519_dalek::SigningKey;

        let key = SigningKey::from_bytes(&[13u8; 32]);
        let pubkey = issuer::pubkey_b64(&key);
        let machine = machine_code();
        let now = 1_800_000_000;
        // 授权在 now 之后 1 小时到期；里程表已经走到 now+2 天（说明时间曾过了到期点）
        let payload = Payload {
            v: LICENSE_VERSION,
            mid: machine.clone(),
            name: "测试".into(),
            plan: "pro".into(),
            iat: now - 86_400,
            exp: now + 3_600,
        };
        let (wire, _) = issuer::issue(&key, &payload).unwrap();
        let mut store = store_with(vec![wire], now - 10 * 86_400, now + 2 * 86_400);
        assert_eq!(
            store.evaluate_with(&pubkey, &machine, now).state,
            "clock_error"
        );
    }

    #[cfg(feature = "issuer")]
    #[test]
    fn tampered_license_fails_verification() {
        use ed25519_dalek::SigningKey;

        let key = SigningKey::from_bytes(&[3u8; 32]);
        let pubkey = issuer::pubkey_b64(&key);
        let payload = Payload {
            v: LICENSE_VERSION,
            mid: machine_code(),
            name: "张三".into(),
            plan: "pro".into(),
            iat: 1_800_000_000,
            exp: 1_802_592_000,
        };
        let (wire, _) = issuer::issue(&key, &payload).unwrap();
        let mut parts: Vec<&str> = wire.split('.').collect();
        let mut bytes = URL_SAFE_NO_PAD.decode(parts[1]).unwrap();
        bytes[0] ^= 0x01;
        let tampered = format!(
            "{}.{}.{}",
            parts[0],
            URL_SAFE_NO_PAD.encode(&bytes),
            parts[2]
        );
        assert!(issuer::parse_with_pubkey(&pubkey, &tampered).is_err());
        parts.clear();
    }
}
