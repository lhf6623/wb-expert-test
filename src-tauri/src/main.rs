#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

const PORT: u16 = 8765;

struct ServerChild(Mutex<Option<Child>>);

fn port_open() -> bool {
    TcpStream::connect_timeout(
        &format!("127.0.0.1:{}", PORT).parse().expect("addr"),
        Duration::from_millis(300),
    )
    .is_ok()
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let resource_dir = app.path().resource_dir()?;
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(data_dir.join("data"))?;

            // 首次运行时把默认 config.json 复制到用户数据目录
            let cfg_path = data_dir.join("config.json");
            if !cfg_path.exists() {
                let _ = std::fs::copy(resource_dir.join("resources/app/config.json"), &cfg_path);
            }

            let mut child: Option<Child> = None;
            if !port_open() {
                let node = resource_dir.join("resources/wbnode.exe");
                let server = resource_dir.join("resources/app/server.mjs");
                let mut cmd = Command::new(&node);
                cmd.arg(&server)
                    .current_dir(resource_dir.join("resources/app"))
                    .env("WB_DATA_DIR", data_dir.join("data"))
                    .env("WB_CONFIG_PATH", &cfg_path)
                    .env("WB_UI_PORT", PORT.to_string())
                    // 打包后 resources/app 里可能没有 version.json，版本号由壳透传，界面才不会显示 v0.0.0
                    .env("WB_APP_VERSION", env!("CARGO_PKG_VERSION"))
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                cmd.creation_flags(CREATE_NO_WINDOW);
                // 关键：清掉这个变量，否则子进程里的 WorkBuddy 会被当成 node 启动
                cmd.env_remove("ELECTRON_RUN_AS_NODE");
                match cmd.spawn() {
                    Ok(c) => child = Some(c),
                    Err(e) => eprintln!("启动本地服务失败: {e}"),
                }
            }

            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(40) {
                if port_open() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }

            let url = format!("http://127.0.0.1:{}", PORT);
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url.parse()?))
                .title(&format!("WorkBuddy 专家回归测试台 v{}", env!("CARGO_PKG_VERSION")))
                .inner_size(1440.0, 960.0)
                .min_inner_size(1024.0, 700.0)
                .center()
                .build()?;

            app.manage(ServerChild(Mutex::new(child)));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                if let Some(state) = window.try_state::<ServerChild>() {
                    if let Ok(mut guard) = state.0.lock() {
                        if let Some(mut c) = guard.take() {
                            let _ = c.kill();
                        }
                    }
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}