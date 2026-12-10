// 独立版授权生成器：单个 exe，免安装。
//
// 构建（release）：
//   pnpm build:web
//   cargo build --manifest-path src-tauri/Cargo.toml --features issuer,custom-protocol --bin license-maker --release
// 产物：src-tauri/target/release/license-maker.exe
//
// 只读取本机私钥（%USERPROFILE%\.wb-license\issuer.key），exe 里没有私钥；
// 窗口用单独的 WebView2 数据目录，可以和主程序同时开着。
#![windows_subsystem = "windows"]

use serde::{Deserialize, Serialize};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use wb_expert_lab::ledger;
use wb_expert_lab::license;
use wb_expert_lab::license::issuer;

const WINDOW_LABEL: &str = "maker";

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct MakerStatus {
    key_path: String,
    key_exists: bool,
    pubkey: Option<String>,
    machine: String,
    ledger_path: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct IssueInput {
    machine: String,
    #[serde(default)]
    name: String,
    days: i64,
    #[serde(default)]
    plan: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Issued {
    wire: String,
    content: String,
    default_name: String,
    machine: String,
    name: String,
    plan: String,
    days: i64,
    iat: i64,
    exp: i64,
    expires: String,
}

fn key_path() -> std::path::PathBuf {
    issuer::key_path_from_env().unwrap_or_else(issuer::default_key_path)
}

fn status_now() -> MakerStatus {
    let path = key_path();
    let key_exists = path.is_file();
    let pubkey = if key_exists {
        issuer::load_key(&path).ok().map(|key| issuer::pubkey_b64(&key))
    } else {
        None
    };
    MakerStatus {
        ledger_path: ledger::path(&path).display().to_string(),
        key_path: path.display().to_string(),
        key_exists,
        pubkey,
        machine: license::machine_code(),
    }
}

#[tauri::command]
fn maker_status() -> MakerStatus {
    status_now()
}

#[tauri::command]
fn maker_keygen() -> Result<MakerStatus, String> {
    let path = key_path();
    if path.is_file() {
        return Err(format!(
            "私钥已经存在：{}\n\n换钥匙会让所有已发出的授权失效，确实要换请先手动删掉它。",
            path.display()
        ));
    }
    let seed = issuer::generate_seed();
    issuer::save_key(&path, &seed)?;
    Ok(status_now())
}

#[tauri::command]
fn maker_issue(input: IssueInput) -> Result<Issued, String> {
    let machine_raw = input.machine.trim().to_string();
    let cleaned: String = machine_raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if machine_raw != "*" && cleaned.len() != 16 {
        return Err(format!(
            "机器码应为 16 位（形如 K3M9-7QXA-2BVT-8NHD），收到的是：{machine_raw}"
        ));
    }
    if !(1..=3650).contains(&input.days) {
        return Err("天数需在 1–3650 之间".into());
    }

    let plan = if input.plan.trim().is_empty() {
        "pro".to_string()
    } else {
        input.plan.trim().to_string()
    };
    let path = key_path();
    let key = issuer::load_key(&path).map_err(|error| format!("{error}\n\n先点「生成私钥…」"))?;
    let payload = issuer::build_payload(&machine_raw, &input.name, &plan, input.days);
    let (wire, content) = issuer::issue(&key, &payload)?;

    let who = if payload.name.trim().is_empty() {
        "未署名".to_string()
    } else {
        payload.name.clone()
    };
    let default_name = format!(
        "{}-{}-{}-{}天.lic",
        ledger::sanitize(&who),
        payload.mid,
        ledger::stamp_now(),
        input.days
    );

    Ok(Issued {
        wire,
        content,
        default_name,
        machine: payload.mid.clone(),
        name: payload.name.clone(),
        plan: payload.plan.clone(),
        days: input.days,
        iat: payload.iat,
        exp: payload.exp,
        expires: license::fmt_date(payload.exp),
    })
}

#[tauri::command]
async fn maker_save(default_name: String, content: String) -> Result<Option<String>, String> {
    let picked = tauri::async_runtime::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title("保存授权文件")
            .add_filter("授权文件", &["lic"])
            .set_file_name(&default_name)
            .save_file()
    })
    .await
    .map_err(|error| format!("打开保存框失败：{error}"))?;

    let Some(path) = picked else {
        return Ok(None);
    };
    std::fs::write(&path, content.as_bytes()).map_err(|e| format!("写授权文件失败：{e}"))?;

    // 记台账：用签发私钥对应的公钥再验一遍，确保记下的都是有效授权
    if let Ok(key) = issuer::load_key(&key_path()) {
        if let Ok(parsed) = issuer::parse_with_pubkey(&issuer::pubkey_b64(&key), &content) {
            let _ = ledger::append(&key_path(), &parsed.payload, &path);
        }
    }

    Ok(Some(path.display().to_string()))
}

#[tauri::command]
fn maker_ledger() -> Result<String, String> {
    ledger::read(&key_path())
}

#[tauri::command]
fn maker_open_ledger() -> Result<(), String> {
    let path = ledger::path(&key_path());
    if !path.is_file() {
        return Err("还没有发放记录".into());
    }
    std::process::Command::new("explorer")
        .arg(&path)
        .spawn()
        .map_err(|e| format!("打开台账失败：{e}"))?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            maker_status,
            maker_keygen,
            maker_issue,
            maker_save,
            maker_ledger,
            maker_open_ledger
        ])
        .setup(|app| {
            // 单独的 WebView2 数据目录：主程序开着的时候也能同时打开这个工具
            let data_dir = app.path().app_local_data_dir()?.join("webview-maker");
            std::fs::create_dir_all(&data_dir)?;

            let builder = WebviewWindowBuilder::new(
                app,
                WINDOW_LABEL,
                WebviewUrl::App("maker.html".into()),
            )
            .title("授权生成器 · WorkBuddy 专家回归测试台")
            .inner_size(780.0, 760.0)
            .min_inner_size(700.0, 640.0)
            .center()
            .data_directory(data_dir);

            #[cfg(debug_assertions)]
            let builder = match std::env::var("WB_WEBVIEW_ARGS") {
                Ok(args) if !args.trim().is_empty() => builder.additional_browser_args(&args),
                _ => builder,
            };

            let _window = builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            eprintln!("授权生成器启动失败：{error}");
            std::process::exit(1);
        });
}
