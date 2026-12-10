// 发码台账：和私钥放在同一个目录，记录每张授权发给谁、什么时候到期。
//
// 只在发码工具（license-gen / 授权生成器）里用得到；随主程序一起编译也无害，
// 因为主程序从来没有导入授权的私钥。

use std::fs;
use std::path::{Path, PathBuf};

use crate::license::Payload;

/// 台账文件和私钥同目录：issued.csv
pub fn path(key_path: &Path) -> PathBuf {
    key_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("issued.csv")
}

/// 追加一行发放记录（首次创建时写表头）。
pub fn append(key_path: &Path, payload: &Payload, out: &Path) -> Result<(), String> {
    use std::io::Write as _;

    let path = path(key_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建台账目录失败：{e}"))?;
    }
    let fresh = !path.exists();
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("写发放台账失败 {}：{e}", path.display()))?;
    if fresh {
        writeln!(file, "\u{feff}签发时间,机器码,姓名,套餐,天数,到期,文件")
            .map_err(|e| e.to_string())?;
    }
    let days = (payload.exp - payload.iat) / 86_400;
    writeln!(
        file,
        "{},{},{},{},{},{},{}",
        csv(&crate::license::fmt_date(payload.iat)),
        csv(&payload.mid),
        csv(if payload.name.is_empty() {
            "（未署名）"
        } else {
            &payload.name
        }),
        csv(if payload.plan.is_empty() {
            "standard"
        } else {
            &payload.plan
        }),
        days,
        csv(&crate::license::fmt_date(payload.exp)),
        csv(&out
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default()),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// 读台账原文（去掉 BOM）；给 GUI 预览 / CLI list 用。
pub fn read(key_path: &Path) -> Result<String, String> {
    let path = path(key_path);
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("还没有发放记录（{}）：{e}", path.display()))?;
    Ok(raw.trim_start_matches('\u{feff}').to_string())
}

/// 文件名里用的「生成时间」：本地时间 YYYYMMDD-HHmm。
#[cfg(windows)]
pub fn stamp_now() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    let mut time: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut time) };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute
    )
}

/// 非 Windows 只用于开发和测试，退回 UTC。
#[cfg(not(windows))]
pub fn stamp_now() -> String {
    let secs = crate::license::now_secs();
    let minutes = secs.rem_euclid(86_400) / 60;
    format!(
        "{}-{:02}{:02}",
        crate::license::fmt_date(secs),
        minutes / 60,
        minutes % 60
    )
}

/// 文件名里不能出现的字符换成下划线。
pub fn sanitize(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| match c {
            ' ' | '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            other => other,
        })
        .collect();
    if cleaned.is_empty() {
        "license".into()
    } else {
        cleaned
    }
}

fn csv(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}
