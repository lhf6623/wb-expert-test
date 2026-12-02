// WorkBuddy 专家回归测试台：Tauri 壳 + Rust 后端。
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

pub fn run() {
    tauri::Builder::default()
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
            let data_dir = app_data.join("data");
            std::fs::create_dir_all(&data_dir)?;
            std::fs::create_dir_all(data_dir.join("shots"))?;

            let config_path = app_data.join("config.json");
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

            let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title(format!("WorkBuddy 专家回归测试台 v{}", env!("CARGO_PKG_VERSION")))
                .inner_size(1440.0, 960.0)
                .min_inner_size(1024.0, 700.0)
                .center();

            // 调试期允许外部挂 WebView2 远程调试端口（自动化验证用）
            #[cfg(debug_assertions)]
            if let Ok(args) = std::env::var("WB_WEBVIEW_ARGS") {
                if !args.trim().is_empty() {
                    builder = builder.additional_browser_args(&args);
                }
            }

            builder.build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
