// CDP 探针：既能验 WorkBuddy（9333），也能验本应用自己的 WebView（9222）。
// 用法：cdp_probe [port] [shot-path] [expression]
use serde_json::json;

use wb_expert_lab::cdp::Client;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let port: u16 = args.next().and_then(|s| s.parse().ok()).unwrap_or(9333);
    let shot_path = args.next().unwrap_or_else(|| "cdp-probe.png".to_string());
    let expression = args.next();

    let client = Client::connect(port).await.map_err(std::io::Error::other)?;
    println!("已连接 CDP :{port}");

    if let Some(expr) = expression {
        let value = client.evaluate(&expr).await.map_err(std::io::Error::other)?;
        println!("eval => {value}");
        return Ok(());
    }

    let title = client.evaluate("document.title").await.map_err(std::io::Error::other)?;
    println!("document.title = {title}");

    let body = client
        .evaluate("(document.body.innerText || '').replace(/\\s+/g, ' ').trim().slice(0, 160)")
        .await
        .map_err(std::io::Error::other)?;
    println!("body.innerText[:160] = {body}");

    client.send("Page.enable", json!({}), 10_000).await.map_err(std::io::Error::other)?;
    let shot = client
        .send("Page.captureScreenshot", json!({ "format": "png" }), 30_000)
        .await
        .map_err(std::io::Error::other)?;
    let data = shot.get("data").and_then(|v| v.as_str()).ok_or("截图数据为空")?;
    let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data)?;
    std::fs::write(&shot_path, &bytes)?;
    println!("截图 {} 字节 -> {}", bytes.len(), shot_path);

    Ok(())
}
