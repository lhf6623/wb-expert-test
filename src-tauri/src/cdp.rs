// 极简 CDP 客户端：连接 WorkBuddy 渲染进程，执行 JS / 截图。
// 对应原 lib/cdp.mjs。
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

pub const DEFAULT_PORT: u16 = 9333;

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

pub struct Client {
    tx: mpsc::UnboundedSender<String>,
    pending: Pending,
    next_id: AtomicU64,
}

fn target_url(target: &Value) -> &str {
    target.get("url").and_then(|v| v.as_str()).unwrap_or("")
}

fn query_param<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = url.split_once('?')?;
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name == key {
            return Some(value);
        }
    }
    None
}

fn is_renderer_page(target: &Value) -> bool {
    target.get("type").and_then(|v| v.as_str()) == Some("page")
        && target_url(target).contains("renderer/index.html")
}

/// 主界面页面的 URL 上没有 windowKind / windowAppId，或者明确写着 main。
fn is_main_window_url(url: &str) -> bool {
    let kind = query_param(url, "windowKind").unwrap_or("main");
    let app_id = query_param(url, "windowAppId").unwrap_or("main");
    let preset = query_param(url, "windowPreset").unwrap_or("main");
    kind == "main" && app_id == "main" && preset != "utility"
}

/// 设置页等辅助窗口和主界面共用 renderer/index.html，只能从 query 上区分。
fn is_auxiliary_window_url(url: &str) -> bool {
    matches!(query_param(url, "windowKind"), Some("settings") | Some("utility"))
        || matches!(query_param(url, "windowPreset"), Some("utility"))
}

/// 优先主界面（renderer/index.html 且不是设置/utility 窗口），
/// 其次 page / webview，最后任意可调试 target。
///
/// 注意：设置窗口也加载 renderer/index.html，URL 里只是多了
/// windowKind=settings / windowPreset=utility。如果只按 URL 含 renderer/index.html
/// 取第一个，设置窗口开着时 CDP 会连到设置页——「切到 WorkBuddy」会切错窗口，
/// 自动化也会在设置页上找不到搜索框。
pub fn pick_target(list: &[Value]) -> Option<&Value> {
    list.iter()
        .find(|t| is_renderer_page(t) && is_main_window_url(target_url(t)))
        .or_else(|| {
            list.iter()
                .find(|t| is_renderer_page(t) && !is_auxiliary_window_url(target_url(t)))
        })
        .or_else(|| list.iter().find(|t| is_renderer_page(t)))
        .or_else(|| list.iter().find(|t| t.get("type").and_then(|v| v.as_str()) == Some("page")))
        .or_else(|| list.iter().find(|t| t.get("type").and_then(|v| v.as_str()) == Some("webview")))
        .or_else(|| list.iter().find(|t| t.get("webSocketDebuggerUrl").is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(id: &str, url: &str, title: &str) -> Value {
        json!({
            "id": id,
            "type": "page",
            "title": title,
            "url": url,
            "webSocketDebuggerUrl": format!("ws://127.0.0.1:9333/devtools/page/{id}"),
        })
    }

    #[test]
    fn skips_settings_window_listed_first() {
        let settings = page(
            "settings",
            "file:///C:/Program%20Files/WorkBuddy/resources/app.asar/renderer/index.html?locale=zh-CN&windowAppId=settings&windowKind=settings&windowId=window%3Asettings%3A1&windowPreset=utility&windowControls=close%2Cmaximize",
            "WorkBuddy",
        );
        let main = page(
            "main",
            "file:///C:/Program%20Files/WorkBuddy/resources/app.asar/renderer/index.html?locale=zh-CN&wbSeedToken=abc",
            "WorkBuddy",
        );
        let list = vec![settings, main];
        assert_eq!(pick_target(&list).unwrap()["id"], "main");
    }

    #[test]
    fn accepts_explicit_main_window_kind() {
        let main = page(
            "main",
            "file:///C:/Program%20Files/WorkBuddy/resources/app.asar/renderer/index.html?windowKind=main&windowAppId=main",
            "WorkBuddy",
        );
        let settings = page(
            "settings",
            "file:///C:/Program%20Files/WorkBuddy/resources/app.asar/renderer/index.html?windowKind=settings&windowPreset=utility",
            "WorkBuddy",
        );
        let list = vec![settings, main];
        assert_eq!(pick_target(&list).unwrap()["id"], "main");
    }

    #[test]
    fn falls_back_when_only_auxiliary_page_exists() {
        let settings = page(
            "settings",
            "file:///C:/Program%20Files/WorkBuddy/resources/app.asar/renderer/index.html?windowKind=settings&windowPreset=utility",
            "WorkBuddy",
        );
        assert_eq!(pick_target(&[settings]).unwrap()["id"], "settings");
    }

    #[test]
    fn ignores_non_renderer_page_when_main_exists() {
        let blank = page("blank", "data:text/html,hi", "data:text/html,hi");
        let main = page(
            "main",
            "file:///C:/Program%20Files/WorkBuddy/resources/app.asar/renderer/index.html?locale=zh-CN",
            "WorkBuddy",
        );
        assert_eq!(pick_target(&[blank, main]).unwrap()["id"], "main");
    }
}

/// 探测调试端口是否可用，返回页面标题
pub async fn probe_page_title(port: u16) -> Option<String> {
    let client = reqwest::Client::builder()
        // 本机直连：开了代理也不能走代理
        .no_proxy()
        .timeout(Duration::from_millis(2500))
        .build()
        .ok()?;
    let list: Value = client
        .get(format!("http://127.0.0.1:{port}/json/list"))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let arr = list.as_array()?;
    let page = pick_target(arr)?;
    Some(page.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string())
}

impl Client {
    pub async fn connect(port: u16) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| e.to_string())?;
        let list: Value = http
            .get(format!("http://127.0.0.1:{port}/json/list"))
            .send()
            .await
            .map_err(|e| format!("连不上调试端口 {port}：{e}"))?
            .json()
            .await
            .map_err(|e| format!("调试端口返回异常：{e}"))?;
        let arr = list.as_array().ok_or("调试端口返回的不是列表")?;
        let page = pick_target(arr).ok_or("没有可用的页面 target")?;
        let ws_url = page
            .get("webSocketDebuggerUrl")
            .and_then(|v| v.as_str())
            .ok_or("target 缺少 webSocketDebuggerUrl")?
            .to_string();

        let (ws, _) = connect_async(&ws_url).await.map_err(|e| format!("CDP 连接失败：{e}"))?;
        let (mut write, mut read) = ws.split();

        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(payload) = rx.recv().await {
                if write.send(Message::Text(payload.into())).await.is_err() {
                    break;
                }
            }
        });

        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let pending_reader = pending.clone();
        tokio::spawn(async move {
            while let Some(Ok(msg)) = read.next().await {
                let text = match msg {
                    Message::Text(text) => text.as_str().to_string(),
                    Message::Close(_) => break,
                    _ => continue,
                };
                let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
                let Some(id) = value.get("id").and_then(|v| v.as_u64()) else { continue };
                let Some(sender) = pending_reader.lock().await.remove(&id) else { continue };
                let _ = if let Some(err) = value.get("error") {
                    sender.send(Err(err.to_string()))
                } else {
                    sender.send(Ok(value.get("result").cloned().unwrap_or(Value::Null)))
                };
            }
            for (_, sender) in pending_reader.lock().await.drain() {
                let _ = sender.send(Err("CDP 连接已关闭（WorkBuddy 被重启或关闭了）".into()));
            }
        });

        Ok(Self { tx, pending, next_id: AtomicU64::new(0) })
    }

    pub async fn send(&self, method: &str, params: Value, timeout_ms: u64) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let payload = json!({ "id": id, "method": method, "params": params }).to_string();
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        self.tx.send(payload).map_err(|e| e.to_string())?;

        match tokio::time::timeout(Duration::from_millis(timeout_ms), receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("CDP 通道断开".into()),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(format!("CDP 调用超时：{method}"))
            }
        }
    }

    pub async fn evaluate(&self, expression: &str) -> Result<Value, String> {
        let result = self
            .send(
                "Runtime.evaluate",
                json!({
                    "expression": expression,
                    "returnByValue": true,
                    "awaitPromise": true,
                    "userGesture": true,
                }),
                30000,
            )
            .await?;
        if let Some(exc) = result.get("exceptionDetails") {
            return Err(format!("页面脚本出错: {exc}"));
        }
        Ok(result.get("result").and_then(|v| v.get("value")).cloned().unwrap_or(Value::Null))
    }

    pub async fn bring_to_front(&self) -> Result<(), String> {
        self.send("Page.bringToFront", json!({}), 10000).await?;
        Ok(())
    }
}
