//! 授权生成器 CLI（只在作者本机使用，不随安装包发布）。
//!
//! 编译：cargo build --features issuer --bin license-gen
//! 位置：src-tauri/target/debug/license-gen.exe（或 release）
//!
//! 用法：
//!   license-gen keygen                         生成私钥（只做一次）
//!   license-gen status [--json]                私钥 / 台账 / 本机机器码
//!   license-gen machine                        打印本机机器码
//!   license-gen new --machine K3M9-... --name 张三 --days 90 [--plan pro] [--out 张三.lic] [--json]
//!   license-gen check --file 张三.lic           发之前自己验一遍
//!   license-gen list                           看发放台账（issued.csv）
//!
//! 私钥默认在 %USERPROFILE%\\.wb-license\\issuer.key，可用 --key 或 WB_ISSUER_KEY 覆盖。
//! 私钥丢了 = 所有授权作废，务必单独备份。

use std::collections::HashMap;
use std::path::PathBuf;

use wb_expert_lab::ledger;
use wb_expert_lab::license;
use wb_expert_lab::license::issuer;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        print_usage();
        std::process::exit(2);
    };
    let options = parse_options(&args[1..]);

    let result = match command {
        "keygen" => keygen(&options),
        "status" => status(&options),
        "machine" => machine(&options),
        "new" => new_license(&options),
        "check" => check(&options),
        "list" => list(&options),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => Err(format!("未知命令：{other}\n\n{USAGE}")),
    };

    if let Err(error) = result {
        eprintln!("出错：{error}");
        std::process::exit(1);
    }
}

const USAGE: &str = "命令：
  keygen                              生成私钥（只做一次）
  status [--json]                     私钥 / 台账 / 本机机器码
  machine                             打印本机机器码
  new --machine <码> --name <姓名> --days <天数> [--plan pro] [--out 文件.lic] [--json]
  check --file <文件.lic>
  list";

fn print_usage() {
    println!("WorkBuddy 测试台 · 授权生成器\n\n{USAGE}");
}

fn parse_options(args: &[String]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if let Some(rest) = arg.strip_prefix("--") {
            if let Some((key, value)) = rest.split_once('=') {
                map.insert(key.to_string(), value.to_string());
            } else if index + 1 < args.len() && !args[index + 1].starts_with("--") {
                map.insert(rest.to_string(), args[index + 1].clone());
                index += 1;
            } else {
                map.insert(rest.to_string(), String::new());
            }
        } else if arg == "-h" || arg == "--help" {
            map.insert("help".into(), String::new());
        }
        index += 1;
    }
    map
}

fn wants_json(options: &HashMap<String, String>) -> bool {
    options.contains_key("json") || options.contains_key("json-out")
}

/// 输出 JSON：给 --json 打到 stdout，给 --json-out 写到文件（避开 Windows 控制台编码问题）。
fn emit_json(options: &HashMap<String, String>, value: &serde_json::Value) {
    if let Some(path) = options
        .get("json-out")
        .filter(|value| !value.trim().is_empty())
    {
        if let Err(error) = std::fs::write(path, value.to_string()) {
            eprintln!("写 JSON 失败 {}：{error}", path);
        }
        return;
    }
    println!("{value}");
}

fn key_path(options: &HashMap<String, String>) -> PathBuf {
    if let Some(path) = options.get("key").filter(|value| !value.trim().is_empty()) {
        return PathBuf::from(path);
    }
    issuer::key_path_from_env().unwrap_or_else(issuer::default_key_path)
}

fn keygen(options: &HashMap<String, String>) -> Result<(), String> {
    let path = key_path(options);
    if path.is_file() {
        return Err(format!(
            "私钥已经存在：{}\n\n如果确实要换钥匙，先手动删掉它（注意：换钥匙会让所有已发出的授权失效）。",
            path.display()
        ));
    }
    let seed = issuer::generate_seed();
    issuer::save_key(&path, &seed)?;
    let key = issuer::load_key(&path)?;
    if wants_json(options) {
        emit_json(
            options,
            &serde_json::json!({
                "keyPath": path.display().to_string(),
                "pubkey": issuer::pubkey_b64(&key),
                "machine": license::machine_code(),
            }),
        );
        return Ok(());
    }
    println!("已生成私钥：{}", path.display());
    println!("对应公钥：{}", issuer::pubkey_b64(&key));
    println!();
    println!("把公钥填进 src-tauri/src/license.rs 的 PUBKEY_B64（如果还没填），然后重新构建。");
    println!("私钥请备份到密码管理器/U 盘；不要提交到仓库、不要发给别人。");
    Ok(())
}

fn status(options: &HashMap<String, String>) -> Result<(), String> {
    let path = key_path(options);
    let exists = path.is_file();
    let pubkey = if exists {
        issuer::load_key(&path)
            .ok()
            .map(|key| issuer::pubkey_b64(&key))
    } else {
        None
    };
    let machine = license::machine_code();
    let ledger_path = ledger::path(&path);

    if wants_json(options) {
        emit_json(
            options,
            &serde_json::json!({
                "keyPath": path.display().to_string(),
                "keyExists": exists,
                "pubkey": pubkey,
                "machine": machine,
                "ledgerPath": ledger_path.display().to_string(),
            }),
        );
        return Ok(());
    }

    println!(
        "私钥：{}（{}）",
        path.display(),
        if exists { "已存在" } else { "未生成" }
    );
    if let Some(pubkey) = &pubkey {
        println!("公钥：{pubkey}");
    }
    println!("本机机器码：{machine}");
    println!("发放台账：{}", ledger_path.display());
    Ok(())
}

fn machine(options: &HashMap<String, String>) -> Result<(), String> {
    let code = license::machine_code();
    if wants_json(options) {
        emit_json(options, &serde_json::json!({ "machine": code }));
    } else {
        println!("{code}");
    }
    Ok(())
}

fn new_license(options: &HashMap<String, String>) -> Result<(), String> {
    let machine = options
        .get("machine")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or("缺少 --machine <机器码>（让用户从激活窗口复制给你）")?;
    let name = options.get("name").cloned().unwrap_or_default();
    let plan = options.get("plan").cloned().unwrap_or_else(|| "pro".into());
    let days: i64 = options
        .get("days")
        .ok_or("缺少 --days <天数>")?
        .trim()
        .parse()
        .map_err(|_| "--days 必须是正整数".to_string())?;
    if days <= 0 {
        return Err("--days 必须大于 0".into());
    }

    let cleaned: String = machine
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if cleaned.len() != 16 && machine.trim() != "*" {
        return Err(format!(
            "机器码应为 16 位（形如 K3M9-7QXA-2BVT-8NHD），收到的是：{machine}"
        ));
    }

    let path = key_path(options);
    let key = issuer::load_key(&path)
        .map_err(|error| format!("{error}\n\n先跑一次：license-gen keygen"))?;

    let payload = issuer::build_payload(machine, &name, &plan, days);
    let (wire, file) = issuer::issue(&key, &payload)?;

    let out = options
        .get("out")
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let who = if name.trim().is_empty() {
                "未署名".to_string()
            } else {
                name.trim().to_string()
            };
            PathBuf::from(format!(
                "{}-{}-{}-{}天.lic",
                ledger::sanitize(&who),
                payload.mid,
                ledger::stamp_now(),
                days
            ))
        });
    std::fs::write(&out, format!("{file}\n"))
        .map_err(|e| format!("写授权文件失败 {}：{e}", out.display()))?;

    ledger::append(&path, &payload, &out)?;

    if wants_json(options) {
        emit_json(
            options,
            &serde_json::json!({
                "file": out.display().to_string(),
                "wire": wire,
                "machine": payload.mid,
                "name": payload.name,
                "plan": payload.plan,
                "days": days,
                "iat": payload.iat,
                "exp": payload.exp,
                "expires": license::fmt_date(payload.exp),
            }),
        );
        return Ok(());
    }

    println!("已签发：{}", out.display());
    println!("  机器码：{}", payload.mid);
    println!(
        "  授权给：{}",
        if payload.name.is_empty() {
            "（未署名）"
        } else {
            &payload.name
        }
    );
    println!(
        "  套餐：{}",
        if payload.plan.is_empty() {
            "standard"
        } else {
            &payload.plan
        }
    );
    println!(
        "  有效期：{} ~ {}（{} 天）",
        license::fmt_date(payload.iat),
        license::fmt_date(payload.exp),
        days
    );
    println!();
    println!("授权码（对方也可以直接粘贴这个，不用发文件）：");
    println!("{wire}");
    Ok(())
}

fn check(options: &HashMap<String, String>) -> Result<(), String> {
    let file = options
        .get("file")
        .filter(|value| !value.trim().is_empty())
        .ok_or("缺少 --file <授权文件.lic>")?;
    let text = std::fs::read_to_string(file).map_err(|e| format!("读不到 {file}：{e}"))?;

    // 先用内置公钥验一遍（用户端走的就是这条路径）
    let via_builtin = license::parse_code(&text).map(|parsed| parsed.payload);
    // 再用本地私钥对应的公钥验一遍（确认文件确实是这把钥匙签的）
    let key = issuer::load_key(&key_path(options)).ok();
    let via_key = key
        .as_ref()
        .and_then(|key| issuer::parse_with_pubkey(&issuer::pubkey_b64(key), &text).ok())
        .map(|parsed| parsed.payload);

    let payload = match (via_builtin.clone(), via_key.clone()) {
        (Ok(payload), _) => payload,
        (_, Some(payload)) => payload,
        (Err(error), None) => return Err(format!("验签失败：{}", error.message)),
    };

    println!(
        "验签：通过（内置公钥：{}；签发私钥：{}）",
        if via_builtin.is_ok() {
            "通过"
        } else {
            "不匹配"
        },
        if via_key.is_some() {
            "通过"
        } else {
            "不匹配"
        }
    );

    let now = license::now_secs();
    let local = license::machine_code();
    let days = if payload.exp > now {
        (payload.exp - now + 86_399) / 86_400
    } else {
        0
    };
    println!("  机器码：{}（本机：{}）", payload.mid, local);
    println!(
        "  授权给：{}",
        if payload.name.is_empty() {
            "（未署名）"
        } else {
            &payload.name
        }
    );
    println!(
        "  有效期：{} ~ {}（剩余 {} 天）",
        license::fmt_date(payload.iat),
        license::fmt_date(payload.exp),
        days
    );
    if payload.exp <= now {
        println!("  状态：已过期");
    } else if license::machine_matches(&payload.mid, &local) {
        println!("  状态：本机可用");
    } else {
        println!("  状态：不是发给本机的（只在对方机器上有效）");
    }
    Ok(())
}

fn list(options: &HashMap<String, String>) -> Result<(), String> {
    let raw = ledger::read(&key_path(options))?;
    print!("{raw}");
    Ok(())
}
