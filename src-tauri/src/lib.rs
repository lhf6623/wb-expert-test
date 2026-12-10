// WorkBuddy 专家回归测试台：Tauri 壳 + Rust 后端。
pub mod auto_loop;
pub mod automation;
pub mod cdp;
pub mod commands;
pub mod env;
pub mod experts;
pub mod ledger;
pub mod license;
pub mod models;
pub mod state;
pub mod store;
pub mod wb;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// 托盘图标 id：既要能在菜单/点击回调里找回它，也要给 auto_loop 更新提示语用
const TRAY_ID: &str = "wb-expert-lab";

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

/// 把主窗口叫出来：托盘点击、托盘菜单「显示测试台」、重复启动都走这里。
/// 最小化过就先还原，隐藏过就先显示，然后抢一次焦点。
fn show_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// 托盘上的悬停提示跟着自动循环走：窗口收起来后，把鼠标停在图标上就知道还在不在跑。
pub fn sync_tray(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let state = app.state::<state::AppState>();
    let info = auto_loop::snapshot(&state);
    let license = license::status(&state);
    let text = if !license::is_usable(&license.state) {
        format!("WorkBuddy 测试台 · {}", license.message)
    } else if info.enabled {
        format!("WorkBuddy 测试台 · 自动循环中（第 {} 轮）", info.count)
    } else if license.state == "trial" {
        format!("WorkBuddy 测试台 · 后台待命（试用剩 {} 天）", license.days_left)
    } else {
        "WorkBuddy 测试台 · 后台待命".to_string()
    };
    let _ = tray.set_tooltip(Some(text));
}

fn build_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示测试台", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle-loop", "开启 / 停止自动循环", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &toggle, &separator, &quit])?;

    // 托盘图标自己会被 App 的资源表接管，这里不保存句柄也不会消失
    let mut tray = TrayIconBuilder::with_id(TRAY_ID);
    // 沿用窗口图标；万一配置里没给图标也不至于起不来
    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    }
    let _tray = tray
        .tooltip("WorkBuddy 测试台 · 后台待命")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "toggle-loop" => {
                let enabled = {
                    let state = app.state::<state::AppState>();
                    !auto_loop::snapshot(&state).enabled
                };
                // 未授权时不允许从托盘开启：把窗口叫出来，让用户看到原因
                if enabled {
                    let state = app.state::<state::AppState>();
                    if crate::license::ensure(state.inner()).is_err() {
                        append_log("tray: loop blocked by license");
                        show_main(app);
                        return;
                    }
                }
                auto_loop::set_enabled(app, enabled);
                append_log(if enabled { "tray: loop on" } else { "tray: loop off" });
            }
            "quit" => {
                append_log("quit from tray");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 左键单击直接叫回窗口；右键留给菜单
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    crate::append_log("tray ready");
    Ok(())
}

pub fn run() {
    install_panic_log();
    append_log("app start");

    let app = tauri::Builder::default()
        // 再次双击时把已有窗口叫回来（否则两个实例抢 WebView2 数据目录，第二个会崩）
        // 窗口可能只是收在托盘里，所以这里也要 show()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app);
        }))
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::remove_run,
            commands::save_config,
            commands::test_port,
            commands::detect_exe,
            commands::pick_exe,
            commands::reveal,
            commands::restart_workbuddy,
            commands::run_test,
            commands::cancel,
            commands::set_loop,
            commands::read_models,
            commands::activate_license,
            commands::pick_license_file,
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
            // 授权状态独立存放；测试/便携时可用 WB_LICENSE_PATH 指到别处
            let license_path = std::env::var("WB_LICENSE_PATH")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|_| app_data.join("license.json"));

            std::fs::create_dir_all(&data_dir)?;
            if let Some(parent) = config_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let app_state = state::AppState::new(
                data_dir,
                config_path.clone(),
                license_path,
                env!("CARGO_PKG_VERSION").to_string(),
            );

            if !config_path.exists() {
                store::write_config(&app_state, &store::default_config())?;
            }

            // 上次异常退出残留的「运行中」标成中断，再落盘一次（旧 runs.json 里的 shot 字段会被重写掉）
            if let Ok(mut runs) = app_state.runs.lock() {
                *runs = store::load_runs(&app_state.runs_path);
            }
            let _ = store::save_runs(&app_state);

            app.manage(app_state);

            // 便携版：exe 同目录放一份 .lic 就自动导入；启动时先把授权状态写进日志
            {
                let handle = app.handle().clone();
                let state = handle.state::<state::AppState>();
                license::import_sidecar(&state);
                let status = license::tick(&state);
                append_log(&format!("[license] {}：{}", status.state, status.message));
            }

            // 授权看门狗：过期 / 时间被回拨时停掉自动循环，别继续跑
            let watcher = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    let status = {
                        let state = watcher.state::<state::AppState>();
                        license::tick(&state)
                    };
                    if !license::is_usable(&status.state) {
                        auto_loop::stop_for_license(&watcher, &status.message);
                    }
                }
            });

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

            let window = builder.build()?;

            // 关窗 = 收进托盘：窗口隐藏后进程、当前批次和自动循环都继续跑。
            // 真要退出走托盘菜单的「退出」。
            let hide_target = window.clone();
            window.on_window_event(move |event| {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    crate::append_log("close requested");
                    api.prevent_close();
                    let _ = hide_target.hide();
                    crate::append_log("window hidden to tray");
                }
            });

            build_tray(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            append_log(&format!("[fatal] {e}"));
            panic!("error while running tauri application: {e}");
        });

    app.run(|_app, event| match event {
        tauri::RunEvent::ExitRequested { .. } => append_log("exit requested"),
        tauri::RunEvent::Exit => append_log("exit"),
        _ => {}
    });
}
