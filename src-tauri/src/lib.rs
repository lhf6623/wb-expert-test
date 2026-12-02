// WorkBuddy 专家回归测试台：Tauri 壳 + Rust 后端。
pub mod auto_loop;
pub mod automation;
pub mod cdp;
pub mod commands;
pub mod env;
pub mod experts;
pub mod models;
pub mod state;
pub mod store;
pub mod wb;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

/// 没有控制台后，panic 和启动错误要落到文件里，否则用户那边就是「静默失败」
pub(crate) fn append_log(line: &str) {
    use std::io::Write;

    let base = std::env::var("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("cn.wbtest.expertlab");
    let _ = std::fs::create_dir_all(&dir);
    let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("app.log"))
    else {
        return;
    };
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let _ = writeln!(file, "[{secs}] {line}");
}

fn install_panic_log() {
    std::panic::set_hook(Box::new(|info| {
        append_log(&format!("[panic] {info}"));
    }));
}

pub fn run() {
    install_panic_log();
    append_log("app start");

    tauri::Builder::default()
        // 再次双击时聚焦已有窗口（否则两个实例抢 WebView2 数据目录，第二个会崩）
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::remove_run,
            commands::save_config,
            commands::detect_exe,
            commands::pick_exe,
            commands::reveal,
            commands::restart_workbuddy,
            commands::run_test,
            commands::cancel,
            commands::set_loop,
        ])
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;

            // 默认放在 %APPDATA%\cn.wbtest.expertlab；需要便携/隔离时可用环境变量覆盖
            let data_dir = std::env::var("WB_DATA_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| app_data.join("data"));
            let config_path = std::env::var("WB_CONFIG_PATH")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| app_data.join("config.json"));

            std::fs::create_dir_all(&data_dir)?;
            std::fs::create_dir_all(data_dir.join("shots"))?;
            if let Some(parent) = config_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let app_state = state::AppState::new(
                data_dir,
                config_path.clone(),
                env!("CARGO_PKG_VERSION").to_string(),
            );

            if !config_path.exists() {
                store::write_config(&app_state, &store::default_config())?;
            }

            // 上次异常退出残留的「运行中」标成中断，并顺带清掉孤儿截图
            if let Ok(mut runs) = app_state.runs.lock() {
                *runs = store::load_runs(&app_state.runs_path);
            }
            let _ = store::save_runs(&app_state);

            app.manage(app_state);

            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title(format!("WorkBuddy 专家回归测试台 v{}", env!("CARGO_PKG_VERSION")))
                .inner_size(1440.0, 960.0)
                .min_inner_size(1024.0, 700.0)
                .center();

            // 仅调试期：允许外部挂 WebView2 远程调试端口（自动化验证用）。
            // release 里整段被裁掉，所以这里用 cfg 内重新绑定，避免出现「多余的 mut」警告。
            #[cfg(debug_assertions)]
            let builder = match std::env::var("WB_WEBVIEW_ARGS") {
                Ok(args) if !args.trim().is_empty() => builder.additional_browser_args(&args),
                _ => builder,
            };

            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            append_log(&format!("[fatal] {e}"));
            panic!("error while running tauri application: {e}");
        });
}
