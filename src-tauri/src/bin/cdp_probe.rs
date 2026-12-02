// CDP 连通性 PoC：验证 Rust 能否直接驱动 WorkBuddy 渲染进程。
// 用法：cargo run --bin cdp_probe [port] [shot-path]
// 做三件事：连 /json/list → Runtime.evaluate 读标题和正文 → Page.captureScreenshot 存盘。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, Mutex};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>;

struct Client {
    tx: mpsc::UnboundedSender<String>,
    pending: Pending,
    next_id: AtomicU64,
}

impl Client {
    async fn connect(port: u16) -> Result<Self, Box<dyn std::error::Error>> {
        let targets: Value = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{port}/json/list"))
            .timeout(Duration::from_secs(5))
            .send()
            .await?
            .json()
            .await?;

        let page = pick_target(&targets).ok_or("没有可用的页面 target")?;
        let ws_url = page
            .get("webSocketDebuggerUrl")
            .and_then(|v| v.as_str())
            .ok_or("target 缺少 webSocketDebuggerUrl")?;
        println!("target: {}", page.get("url").and_then(|v| v.as_str()).unwrap_or("?"));
        println!("ws: {ws_url}");

        let (ws, _) = connect_async(ws_url).await?;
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
                let _ = sender.send(Err("CDP 连接已关闭".to_string()));
            }
        });

        Ok(Self { tx, pending, next_id: AtomicU64::new(0) })
    }

    async fn send(&self, method: &str, params: Value, timeout_ms: u64) -> Result<Value, String> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let payload = json!({ "id": id, "method": method, "params": params }).to_string();
        let (sender, receiver) = oneshot::channel();
        self.pending.lock().await.insert(id, sender);
        self.tx.send(payload).map_err(|e| e.to_string())?;

        match tokio::time::timeout(Duration::from_millis(timeout_ms), receiver).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("CDP 通道断开".to_string()),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(format!("CDP 调用超时：{method}"))
            }
        }
    }

    async fn evaluate(&self, expression: &str) -> Result<Value, String> {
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
}

fn pick_target(targets: &Value) -> Option<&Value> {
    let list = targets.as_array()?;
    let by = |pred: &dyn Fn(&Value) -> bool| list.iter().find(|t| pred(t));
    by(&|t| {
        t.get("type").and_then(|v| v.as_str()) == Some("page")
            && t.get("url").and_then(|v| v.as_str()).unwrap_or("").contains("renderer/index.html")
    })
    .or_else(|| by(&|t| t.get("type").and_then(|v| v.as_str()) == Some("page")))
    .or_else(|| by(&|t| t.get("type").and_then(|v| v.as_str()) == Some("webview")))
    .or_else(|| by(&|t| t.get("webSocketDebuggerUrl").is_some()))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let port: u16 = args.next().and_then(|s| s.parse().ok()).unwrap_or(9333);
    let shot_path = args.next().unwrap_or_else(|| "cdp-probe.png".to_string());

    let client = Client::connect(port).await?;
    println!("已连接 CDP :{port}");

    let title = client.evaluate("document.title").await?;
    println!("document.title = {title}");

    let body = client.evaluate("(document.body.innerText || '').replace(/\\s+/g, ' ').trim().slice(0, 160)").await?;
    println!("body.innerText[:160] = {body}");

    client.send("Page.enable", json!({}), 10_000).await?;
    let shot = client.send("Page.captureScreenshot", json!({ "format": "png" }), 30_000).await?;
    let data = shot.get("data").and_then(|v| v.as_str()).ok_or("截图数据为空")?;
    let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data)?;
    std::fs::write(&shot_path, &bytes)?;
    println!("截图 {} 字节 -> {}", bytes.len(), shot_path);

    Ok(())
}
