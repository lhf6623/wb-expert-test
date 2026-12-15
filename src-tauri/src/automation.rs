// 「召唤专家 → 发送测试语句 → 取回回答」的自动化编排（对应原 lib/automation.mjs）。
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::cdp::Client;
use crate::models::{CmdError, Run};
use crate::state::AppState;
use crate::store;
use crate::wb;

const STEP_IDLE_WAIT_MS: u64 = 5 * 60 * 1000;
const STABLE_FALLBACK_MS: u128 = 12_000;

pub struct Outcome {
    pub answer: String,
    pub conversation: String,
}

pub struct RunSummary {
    pub status: String,
    pub error: String,
}

pub struct RunFailure {
    pub step: String,
    pub message: String,
    pub hint: String,
}

impl RunFailure {
    pub fn new(step: impl Into<String>, message: impl Into<String>) -> Self {
        Self { step: step.into(), message: message.into(), hint: String::new() }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

fn step_text(key: &str) -> &'static str {
    match key {
        "connect" => "连接 WorkBuddy 渲染进程",
        "idle" => "等待上一次生成结束",
        "open-experts" => "打开专家市场",
        "search" => "搜索专家",
        "open-detail" => "打开专家详情",
        "summon" => "召唤专家",
        "model" => "切换模型",
        "fill" => "填入测试语句",
        "send" => "发送消息",
        "wait" => "等待专家回复",
        "collect" => "取回回答",
        _ => "运行中",
    }
}

fn set_step(state: &AppState, id: &str, key: &str) {
    let text = step_text(key).to_string();
    store::update_run(state, id, |run| {
        run.step = key.to_string();
        run.step_text = text.clone();
    });
    store::append_log(state, id, text);
}

fn set_stage(state: &AppState, id: &str, stage: &str) {
    store::update_run(state, id, |run| run.stage = Some(stage.to_string()));
}

fn js_literal(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

async fn sleep(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

fn check_abort(state: &AppState) -> Result<(), RunFailure> {
    if state.abort.load(std::sync::atomic::Ordering::SeqCst) {
        Err(RunFailure::new("cancel", "已被手动取消"))
    } else {
        Ok(())
    }
}

async fn eval_text(client: &Client, expression: &str, step: &str) -> Result<String, RunFailure> {
    let value = client
        .evaluate(expression)
        .await
        .map_err(|e| RunFailure::new(step, format!("页面脚本出错：{e}")))?;
    Ok(match value {
        Value::String(text) => text,
        Value::Null => String::new(),
        other => other.to_string(),
    })
}

async fn eval_bool(client: &Client, expression: &str, step: &str) -> Result<bool, RunFailure> {
    let value = client
        .evaluate(expression)
        .await
        .map_err(|e| RunFailure::new(step, format!("页面脚本出错：{e}")))?;
    Ok(value.as_bool().unwrap_or(false))
}

/// 轮询执行一段 JS 直到返回真值
async fn wait_for(client: &Client, body: &str, timeout_ms: u64, step: &str) -> Result<bool, RunFailure> {
    let expression = format!("(function(){{ {body} }})()");
    let start = Instant::now();
    while start.elapsed().as_millis() < timeout_ms as u128 {
        if eval_bool(client, &expression, step).await? {
            return Ok(true);
        }
        sleep(250).await;
    }
    Ok(false)
}

async fn is_generating(client: &Client) -> Result<bool, RunFailure> {
    eval_bool(
        client,
        "(function(){ return [...document.querySelectorAll('button')].some(b => ((b.innerText||'').trim() === '停止')); })()",
        "idle",
    )
    .await
}

/// 模型名比较：忽略大小写和连续空白（页面文案里可能有全角空格/多余空格）
pub fn same_model(left: &str, right: &str) -> bool {
    let norm = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let left = norm(left);
    !left.is_empty() && left == norm(right)
}

/// 从下拉列表里挑出要点的那个（同名精确匹配，已忽略大小写/空白）
pub fn contains_model(items: &[wb::ModelItem], wanted: &str) -> bool {
    items.iter().any(|item| same_model(&item.name, wanted))
}

fn normalize(text: &str) -> String {
    text.replace('\u{200b}', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_placeholder(text: &str) -> bool {
    let trimmed = text.trim_start();
    ["等待模型响应", "准备中", "思考中", "等待中"]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
        || trimmed.starts_with("正在思考")
        || trimmed.starts_with("正在生成")
        || trimmed.starts_with("正在处理")
        || trimmed.starts_with("正在调用")
        || trimmed.starts_with("正在读取")
        || trimmed.starts_with("正在准备")
}

fn strip_status_lead(text: &str) -> String {
    let trimmed = text.trim_start();
    for prefix in ["已完成", "已处理", "已停止"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            let rest = rest.trim_start();
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            let after = rest.chars().skip(digits.len()).collect::<String>();
            let after = after.trim_start();
            if let Some(tail) = after.strip_prefix('s') {
                return tail.trim_start().to_string();
            }
            if let Some(tail) = after.strip_prefix('秒') {
                return tail.trim_start().to_string();
            }
            return rest.to_string();
        }
    }
    trimmed.to_string()
}

async fn insert_text(client: &Client, text: &str) -> Result<(), RunFailure> {
    client
        .send("Input.insertText", json!({ "text": text }), 15000)
        .await
        .map_err(|e| RunFailure::new("fill", format!("输入失败：{e}")))?;
    Ok(())
}

async fn select_all(client: &Client) -> Result<(), RunFailure> {
    let down = json!({
        "type": "rawKeyDown", "modifiers": 2, "key": "a", "code": "KeyA",
        "windowsVirtualKeyCode": 65, "nativeVirtualKeyCode": 65, "commands": ["selectAll"],
    });
    let up = json!({
        "type": "keyUp", "modifiers": 2, "key": "a", "code": "KeyA",
        "windowsVirtualKeyCode": 65, "nativeVirtualKeyCode": 65,
    });
    client.send("Input.dispatchKeyEvent", down, 10000).await.map_err(|e| RunFailure::new("fill", e))?;
    client.send("Input.dispatchKeyEvent", up, 10000).await.map_err(|e| RunFailure::new("fill", e))?;
    Ok(())
}

async fn press_backspace(client: &Client) -> Result<(), RunFailure> {
    client
        .send(
            "Input.dispatchKeyEvent",
            json!({ "type": "rawKeyDown", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8 }),
            10000,
        )
        .await
        .map_err(|e| RunFailure::new("fill", e))?;
    client
        .send(
            "Input.dispatchKeyEvent",
            json!({ "type": "keyUp", "key": "Backspace", "code": "Backspace", "windowsVirtualKeyCode": 8, "nativeVirtualKeyCode": 8 }),
            10000,
        )
        .await
        .map_err(|e| RunFailure::new("fill", e))?;
    Ok(())
}

async fn composer_text(client: &Client) -> Result<String, RunFailure> {
    eval_text(client, "(window.__wb.composer() || {}).innerText || ''", "fill").await
}

async fn focus_composer(client: &Client) -> Result<(), RunFailure> {
    client
        .evaluate(
            r#"(function(){
  const el = window.__wb.composer();
  if (!el) return null;
  const r = el.getBoundingClientRect();
  const x = r.left + r.width / 2, y = r.top + r.height / 2;
  for (const t of ['pointerdown','mousedown','pointerup','mouseup','click']) {
    const C = t.startsWith('pointer') ? PointerEvent : MouseEvent;
    el.dispatchEvent(new C(t, { bubbles: true, clientX: x, clientY: y }));
  }
  el.focus();
  return 'ok';
})()"#,
        )
        .await
        .map_err(|e| RunFailure::new("fill", e))?;
    Ok(())
}

async fn model_items(client: &Client, step: &str) -> Result<Vec<wb::ModelItem>, RunFailure> {
    let raw = eval_text(client, wb::LIST_MODELS_JS, step).await?;
    serde_json::from_str(&raw).map_err(|e| RunFailure::new(step, format!("模型列表解析失败：{e}")))
}

/// 把 WorkBuddy 的模型切到 wanted（空 = 不切），返回切换后页面上的模型名。
///
/// 只认页面上的实际结果：点完之后按钮文字必须变成目标模型，否则直接报错——
/// 静默跑在别的模型上，正是「免费额度用完还继续跑、结果跑不下去」的来源。
async fn select_model(
    client: &Client,
    state: &AppState,
    run_id: &str,
    wanted: &str,
) -> Result<String, RunFailure> {
    let wanted = wanted.trim();
    let current = eval_text(client, "window.__wb.modelLabel()", "model").await?;

    if current.is_empty() {
        if wanted.is_empty() {
            store::append_log(state, run_id, "页面上没找到模型选择器，沿用 WorkBuddy 当前模型");
            return Ok(String::new());
        }
        return Err(RunFailure::new("model", format!("要切到「{wanted}」，但页面上没找到模型选择器"))
            .with_hint("确认 WorkBuddy 停在有输入框的任务页再试"));
    }

    if wanted.is_empty() {
        store::append_log(state, run_id, format!("未指定模型，沿用 WorkBuddy 当前模型：{current}"));
        return Ok(current);
    }
    if same_model(&current, wanted) {
        store::append_log(state, run_id, format!("模型已经是 {current}，无需切换"));
        return Ok(current);
    }

    let _ = client.evaluate("window.__wb.openModelMenu()").await;
    let opened = wait_for(client, "return !!window.__wb.modelPopover();", 4000, "model").await?;
    if !opened {
        return Err(RunFailure::new("model", "打不开 WorkBuddy 的模型下拉菜单")
            .with_hint("页面结构可能变了：先点「读取模型」看能不能列出模型"));
    }

    let items = model_items(client, "model").await?;
    if !contains_model(&items, wanted) {
        let _ = client.evaluate("window.__wb.closeModelMenu()").await;
        let preview: Vec<String> = items
            .iter()
            .map(|item| item.name.clone())
            .filter(|name| !name.is_empty())
            .take(8)
            .collect();
        let hint = if preview.is_empty() {
            "下拉列表是空的：点「读取模型」看看 WorkBuddy 现在有哪些模型".to_string()
        } else {
            format!("当前可选：{}（共 {} 个）", preview.join(" / "), items.len())
        };
        return Err(RunFailure::new("model", format!("WorkBuddy 的模型列表里没有「{wanted}」")).with_hint(hint));
    }

    let picked = eval_text(client, &format!("window.__wb.pickModel({})", js_literal(wanted)), "model").await?;
    if picked.is_empty() {
        let _ = client.evaluate("window.__wb.closeModelMenu()").await;
        return Err(RunFailure::new("model", format!("点击「{wanted}」失败")));
    }

    let start = Instant::now();
    let mut now = current.clone();
    while start.elapsed().as_millis() < 5000 {
        now = eval_text(client, "window.__wb.modelLabel()", "model").await?;
        if same_model(&now, wanted) {
            store::append_log(state, run_id, format!("模型已切换：{current} → {now}"));
            return Ok(now);
        }
        sleep(200).await;
    }
    Err(RunFailure::new("model", format!("点了「{picked}」，但按钮上还是「{now}」"))
        .with_hint("这个模型当前可能不可用（额度用完 / 未订阅），换一个再试"))
}

async fn click_send(client: &Client) -> Result<bool, RunFailure> {
    let aria = eval_bool(
        client,
        r#"(function(){ const el = [...document.querySelectorAll('[aria-label]')].find(e => e.getAttribute('aria-label') === '发送' && window.__wb.visible(e)); if (!el) return false; window.__wb.clickEl(el); return true; })()"#,
        "send",
    )
    .await?;
    if aria {
        return Ok(true);
    }
    eval_bool(
        client,
        r#"(function(){ const el = [...document.querySelectorAll('button')].filter(e => window.__wb.visible(e) && !e.disabled).pop(); if (!el) return false; window.__wb.clickEl(el); return true; })()"#,
        "send",
    )
    .await
}

pub async fn run(
    state: &AppState,
    run_id: &str,
    port: u16,
    expert: &str,
    prompt: &str,
    model: &str,
    timeout_ms: u64,
) -> Result<Outcome, RunFailure> {
    if prompt.trim().is_empty() {
        return Err(RunFailure::new("args", "测试语句为空"));
    }

    set_step(state, run_id, "connect");
    let client = Client::connect(port)
        .await
        .map_err(|e| RunFailure::new("connect", format!("连不上 WorkBuddy 调试端口：{e}")))?;
    client
        .evaluate(wb::HELPERS)
        .await
        .map_err(|e| RunFailure::new("connect", format!("注入页面助手失败：{e}")))?;
    store::append_log(state, run_id, "已连接 WorkBuddy 渲染进程（CDP）");
    check_abort(state)?;

    // 0. 上一次还在生成就等它结束
    set_step(state, run_id, "idle");
    if is_generating(&client).await? {
        store::append_log(state, run_id, "检测到上一个任务仍在生成，等待结束…");
        let start = Instant::now();
        loop {
            check_abort(state)?;
            if !is_generating(&client).await? {
                break;
            }
            if start.elapsed().as_millis() > STEP_IDLE_WAIT_MS as u128 {
                return Err(RunFailure::new("idle", "上一条消息仍在生成，等待超时")
                    .with_hint("可以点 WorkBuddy 界面上的「停止」后再试"));
            }
            sleep(1000).await;
        }
    }

    // 1. 专家页
    set_step(state, run_id, "open-experts");
    let has_search = eval_bool(
        &client,
        &format!("(function(){{ return !!document.querySelector({}) }})()", js_literal(wb::SEARCH_INPUT)),
        "open-experts",
    )
    .await?;
    if !has_search {
        // 精确文字 → 包含文字 → aria-label/title 兜底（会话视图里侧边栏可能只剩图标）
        let clicked = eval_bool(
            &client,
            r#"(function(){
  const want = '专家·技能·连接器';
  let el = window.__wb.findByText(want, { exact: true }) || window.__wb.findByText(want, { exact: false });
  if (!el) {
    el = [...document.querySelectorAll('[aria-label],[title]')].find(e => {
      const label = (e.getAttribute('aria-label') || '') + ' ' + (e.getAttribute('title') || '');
      return label.includes('专家') && window.__wb.visible(e);
    });
  }
  if (!el) return false;
  window.__wb.clickEl(el);
  return true;
})()"#,
            "open-experts",
        )
        .await?;
        if !clicked {
            return Err(RunFailure::new("open-experts", "找不到左侧「专家·技能·连接器」入口")
                .with_hint("请确认 WorkBuddy 主窗口正常，或版本界面已变更"));
        }
        store::append_log(state, run_id, "已打开「专家」页");
        let ok = wait_for(
            &client,
            &format!("return !!document.querySelector({})", js_literal(wb::SEARCH_INPUT)),
            15000,
            "open-experts",
        )
        .await?;
        if !ok {
            return Err(RunFailure::new("open-experts", "专家页加载超时"));
        }
    }

    // 2. 搜索
    set_step(state, run_id, "search");
    let _ = client
        .evaluate(r#"(function(){ [...document.querySelectorAll('[aria-label="清除搜索"]')].forEach(x=>x.click()); })()"#)
        .await;
    sleep(300).await;
    check_abort(state)?;
    client
        .evaluate(&format!(
            "window.__wb.setText(document.querySelector({}), {})",
            js_literal(wb::SEARCH_INPUT),
            js_literal(expert)
        ))
        .await
        .map_err(|e| RunFailure::new("search", format!("填写搜索框失败：{e}")))?;
    store::append_log(state, run_id, format!("搜索专家：{expert}"));

    let name = js_literal(expert);
    let found = wait_for(
        &client,
        &format!("return !!window.__wb.findExpert({name});"),
        20000,
        "search",
    )
    .await?;
    if !found {
        let body = eval_text(&client, "document.body.innerText", "search").await?;
        let hint = if body.contains("没有找到") || body.contains("无结果") {
            "市场里没有搜到这位专家，请检查专家名是否与市场里显示的文字完全一致".to_string()
        } else {
            let lines: Vec<String> = body
                .lines()
                .map(|line| line.trim().to_string())
                .filter(|line| line.len() > 1 && line.len() < 40 && !line.starts_with("找到") && !line.starts_with("付费"))
                .take(5)
                .collect();
            if lines.is_empty() {
                "搜索结果里没出现该专家卡片，请把专家名改成市场卡片上显示的标题（需完全一致）。".to_string()
            } else {
                format!("搜索结果里的卡片标题是：{}。把专家名改成卡片上的标题，且需完全一致。", lines.join(" / "))
            }
        };
        return Err(RunFailure::new("search", format!("未找到专家：{expert}")).with_hint(hint));
    }

    // 3. 打开详情
    set_step(state, run_id, "open-detail");
    let hit = eval_bool(
        &client,
        &format!(
            "(function(){{ const el = window.__wb.findExpert({name}); if (!el) return false; window.__wb.clickEl(el); return true; }})()"
        ),
        "open-detail",
    )
    .await?;
    if !hit {
        return Err(RunFailure::new("open-detail", "点击专家卡片失败"));
    }
    let ok_summon = wait_for(
        &client,
        "return [...document.querySelectorAll('button')].some(b => (b.innerText||'').trim() === '召唤' && window.__wb.visible(b));",
        15000,
        "open-detail",
    )
    .await?;
    if !ok_summon {
        return Err(RunFailure::new("open-detail", "专家详情里没有出现「召唤」按钮")
            .with_hint("可能该专家未购买/未上架，或详情结构变化"));
    }
    store::append_log(state, run_id, "已打开专家详情");

    // 4. 召唤
    set_step(state, run_id, "summon");
    let summoned = eval_bool(&client, "(function(){ return !!window.__wb.clickText('召唤') })()", "summon").await?;
    if !summoned {
        return Err(RunFailure::new("summon", "点击「召唤」失败"));
    }
    let composer_ready = wait_for(
        &client,
        "return !!document.querySelector('[contenteditable=\"true\"]');",
        20000,
        "summon",
    )
    .await?;
    if !composer_ready {
        return Err(RunFailure::new("summon", "召唤后没有找到输入框"));
    }
    sleep(1200).await;
    store::append_log(state, run_id, "已召唤专家，进入新任务");

    // 4.5 切模型：召唤进的是新会话，模型可能被重置，所以放在召唤之后、填语句之前
    set_step(state, run_id, "model");
    check_abort(state)?;
    let used_model = select_model(&client, state, run_id, model).await?;
    if !used_model.is_empty() {
        store::update_run(state, run_id, |run| run.model = used_model.clone());
    }
    check_abort(state)?;

    // 5. 填测试语句（召唤会预填默认提示词，用 Ctrl+A 整体覆盖）
    set_step(state, run_id, "fill");
    check_abort(state)?;
    focus_composer(&client).await?;
    sleep(200).await;
    select_all(&client).await?;
    sleep(120).await;
    insert_text(&client, prompt).await?;
    sleep(400).await;
    let mut typed = composer_text(&client).await?;

    if normalize(&typed) != normalize(prompt) {
        store::append_log(state, run_id, "输入框内容和测试语句不一致，清空重填一次");
        focus_composer(&client).await?;
        select_all(&client).await?;
        press_backspace(&client).await?;
        sleep(200).await;
        insert_text(&client, prompt).await?;
        sleep(400).await;
        typed = composer_text(&client).await?;
    }

    if normalize(&typed) != normalize(prompt) {
        let preview: String = normalize(&typed).chars().take(60).collect();
        return Err(RunFailure::new("fill", "输入框内容和测试语句不一致，已中止发送")
            .with_hint(format!("输入框里实际是：{preview}…")));
    }
    store::append_log(state, run_id, "测试语句已填入输入框（内容已校验）");

    // 6. 发送
    set_step(state, run_id, "send");
    let prev_agents = eval_text(&client, "String(document.querySelectorAll('.cr-agent').length)", "send")
        .await?
        .parse::<i64>()
        .unwrap_or(0);
    if !click_send(&client).await? {
        return Err(RunFailure::new("send", "点击发送按钮失败"));
    }
    let head: String = prompt.chars().take(20).collect();
    let appeared = wait_for(
        &client,
        &format!(
            "return document.querySelectorAll('.cr-agent').length > {prev_agents} || (document.body.innerText||'').includes({});",
            js_literal(&head)
        ),
        20000,
        "send",
    )
    .await?;
    if !appeared {
        return Err(RunFailure::new("send", "消息似乎没有发出去"));
    }
    let sent_text = eval_text(
        &client,
        "(function(){ const els=[...document.querySelectorAll('.cr-self-bubble')]; const last=els[els.length-1]; return last ? (last.innerText||'').trim() : ''; })()",
        "send",
    )
    .await?;
    if !sent_text.is_empty() && normalize(&sent_text) != normalize(prompt) {
        let preview: String = normalize(&sent_text).chars().take(40).collect();
        store::append_log(state, run_id, format!("⚠ 发出的消息和测试语句不完全一致：{preview}"));
    }
    store::append_log(state, run_id, "已发送，等待专家回复…");

    // 7. 等生成结束：以界面「已完成 Ns / 已停止」为准，正文稳定只作兜底
    set_step(state, run_id, "wait");
    let wait_start = Instant::now();
    let mut last_signature: Option<String> = None;
    let mut stable_since = Instant::now();
    let mut last_stage = String::new();
    let mut finished = false;

    while (wait_start.elapsed().as_millis() as u64) < timeout_ms {
        check_abort(state)?;
        let raw = eval_text(&client, wb::SNAPSHOT_JS, "wait").await?;
        let snap: Value = serde_json::from_str(&raw)
            .map_err(|e| RunFailure::new("wait", format!("状态快照解析失败：{e}")))?;
        let state_key = snap.get("state").and_then(|v| v.as_str()).unwrap_or("none");
        let stage = snap.get("stage").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let len = snap.get("len").and_then(|v| v.as_i64()).unwrap_or(0);
        let content = snap.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();

        if !stage.is_empty() && stage != last_stage {
            last_stage = stage.clone();
            set_stage(state, run_id, &stage);
            store::append_log(state, run_id, format!("进度：{stage}"));
        }

        if state_key == "done" {
            finished = true;
            break;
        }
        if state_key == "aborted" {
            let label = if stage.is_empty() { "已停止".to_string() } else { stage };
            return Err(RunFailure::new("wait", format!("生成被中断（{label}）"))
                .with_hint("可能是手动点了停止，或模型/额度异常"));
        }

        let signature = format!("{state_key}|{stage}|{len}|{}", content.chars().rev().take(40).collect::<String>());
        if last_signature.as_deref() != Some(signature.as_str()) {
            last_signature = Some(signature);
            stable_since = Instant::now();
        }
        let stable_ms = stable_since.elapsed().as_millis();

        // 兜底：界面上完全没有完成标记时，正文稳定 12 秒且不是占位文案
        if state_key == "nomarker" && stable_ms >= STABLE_FALLBACK_MS && len > 0 && !is_placeholder(&content) {
            finished = true;
            store::append_log(state, run_id, "界面上没有「已完成」标记，按正文稳定 12 秒判定结束");
            break;
        }

        sleep(600).await;
    }

    if !finished {
        store::append_log(state, run_id, format!("等待超时（{}），仍尝试取回已生成的内容", if last_stage.is_empty() { "状态未知" } else { &last_stage }));
    } else {
        store::append_log(state, run_id, format!("专家回复完成（{}）", if last_stage.is_empty() { "已完成".to_string() } else { last_stage.clone() }));
    }

    // 8. 取回答案
    set_step(state, run_id, "collect");
    let answer = eval_text(
        &client,
        r#"(function(){
  const agents = [...document.querySelectorAll('.cr-agent')];
  const last = agents[agents.length - 1];
  if (!last) return '';
  const md = last.querySelector('.cr-agent__content .cr-markdown') || last.querySelector('.cr-agent__content');
  if (!md) return '';
  const clone = md.cloneNode(true);
  clone.querySelectorAll('button, .conversation-finished-footer, .cr-toolbar').forEach(e => e.remove());
  return (clone.innerText || '').trim();
})()"#,
        "collect",
    )
    .await?;
    let answer = strip_status_lead(&answer);
    if answer.is_empty() {
        return Err(RunFailure::new("collect", "没有取到专家的回答"));
    }

    let conversation = eval_text(
        &client,
        "(function(){ const el=document.querySelector('[class*=conversation-title],[class*=ConversationTitle],h1'); return el ? (el.innerText||'').trim() : document.title; })()",
        "collect",
    )
    .await?;

    Ok(Outcome { answer, conversation: conversation.chars().take(80).collect() })
}

/// 一轮测试的完整生命周期：跑自动化 + 落盘结果 + 复位状态
pub async fn execute(
    state: &AppState,
    run_id: &str,
    port: u16,
    expert: &str,
    prompt: &str,
    model: &str,
    timeout_ms: u64,
) -> RunSummary {
    let started = Instant::now();
    let limit = Duration::from_millis(timeout_ms + 90_000);
    let outcome =
        match tokio::time::timeout(limit, run(state, run_id, port, expert, prompt, model, timeout_ms)).await {
        Ok(Ok(outcome)) => Ok(outcome),
        Ok(Err(failure)) => Err(failure),
        Err(_) => Err(RunFailure::new("timeout", "超过超时时间仍未完成，已自动中断")
            .with_hint("WorkBuddy 可能卡住了：可以点「取消」，再手动看一眼 WorkBuddy 的状态")),
    };

    let elapsed = started.elapsed().as_millis() as i64;

    let summary = match outcome {
        Ok(outcome) => {
            let answer_len = outcome.answer.chars().count();
            let conversation = outcome.conversation.clone();
            store::update_run(state, run_id, |run| {
                run.status = "done".into();
                run.answer = outcome.answer.clone();
                run.conversation = conversation;
                run.ms = elapsed;
                run.finished_at = Some(store::now_ms());
                run.step = "done".into();
                run.step_text = "完成".into();
                run.stage = None;
            });
            store::append_log(
                state,
                run_id,
                format!("完成，用时 {:.1}s，回答 {} 字", elapsed as f64 / 1000.0, answer_len),
            );
            RunSummary { status: "done".into(), error: String::new() }
        }
        Err(failure) => {
            let hint = failure.hint.clone();
            let message = failure.message.clone();
            store::update_run(state, run_id, |run| {
                run.status = "error".into();
                run.step = failure.step.clone();
                run.step_text = "失败".into();
                run.error = failure.message.clone();
                run.hint = hint;
                run.finished_at = Some(store::now_ms());
                run.ms = 0;
                run.stage = None;
            });
            RunSummary { status: "error".into(), error: message }
        }
    };

    let _ = store::save_runs(state);
    // busy / abort 由调用方（单次命令、批次、自动循环）负责收尾，
    // 这样一批多个专家之间不会把 busy 放掉
    summary
}

pub fn new_run_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("r{nanos:x}")
}

pub fn ensure_busy(state: &AppState) -> Result<(), CmdError> {
    state
        .busy
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .map(|_| ())
        .map_err(|_| CmdError::new("BUSY", "已有任务在运行中，请稍候"))
}

pub fn new_run(expert: &str, prompt: &str, model: &str) -> Run {
    new_run_with_batch(expert, prompt, model, None, None)
}

/// loop_origin: (自动循环第几轮, 触发原因)；手动测试传 None
pub fn new_run_with_batch(
    expert: &str,
    prompt: &str,
    model: &str,
    batch: Option<(&str, u32, u32)>,
    loop_origin: Option<(u32, &str)>,
) -> Run {
    Run {
        id: new_run_id(),
        expert: expert.to_string(),
        prompt: prompt.to_string(),
        model: model.trim().to_string(),
        auto: loop_origin.map(|(_, reason)| reason.to_string()).unwrap_or_default(),
        status: "running".into(),
        step: "connect".into(),
        step_text: step_text("connect").to_string(),
        started_at: store::now_ms(),
        finished_at: None,
        answer: String::new(),
        ms: 0,
        error: String::new(),
        hint: String::new(),
        conversation: String::new(),
        stage: None,
        logs: Some(Vec::new()),
        batch_id: batch.map(|(id, _, _)| id.to_string()),
        batch_index: batch.map(|(_, index, _)| index),
        batch_total: batch.map(|(_, _, total)| total),
        loop_round: loop_origin.map(|(round, _)| round),
    }
}

/// 一批的汇总（自动循环据此决定失败计数/下一轮）
pub struct BatchSummary {
    pub total: u32,
    pub succeeded: u32,
    pub failed: u32,
    pub aborted: bool,
    pub last_error: String,
}

/// 串行跑完一批专家：上一个跑完（无论成败）才跑下一个。
/// 中途取消会停掉当前专家并丢弃剩余专家。
pub async fn execute_batch(
    state: &AppState,
    experts: &[String],
    prompt: &str,
    model: &str,
    port: u16,
    timeout_ms: u64,
    batch_id: &str,
    loop_origin: Option<(u32, &str)>,
) -> BatchSummary {
    let total = experts.len() as u32;
    let mut summary = BatchSummary { total, succeeded: 0, failed: 0, aborted: false, last_error: String::new() };

    for (index, expert) in experts.iter().enumerate() {
        if state.abort.load(std::sync::atomic::Ordering::SeqCst) {
            summary.aborted = true;
            break;
        }

        let run = new_run_with_batch(
            expert,
            prompt,
            model,
            Some((batch_id, index as u32 + 1, total)),
            loop_origin,
        );
        let run_id = run.id.clone();
        if let Ok(mut runs) = state.runs.lock() {
            runs.insert(0, run);
        }
        let _ = store::save_runs(state);

        let result = execute(state, &run_id, port, expert, prompt, model, timeout_ms).await;
        if result.status == "done" {
            summary.succeeded += 1;
        } else {
            summary.failed += 1;
            summary.last_error = result.error;
        }

        if state.abort.load(std::sync::atomic::Ordering::SeqCst) {
            summary.aborted = true;
            break;
        }
    }

    summary
}

#[cfg(test)]
mod model_tests {
    use super::*;

    #[test]
    fn same_model_ignores_case_and_spacing() {
        assert!(same_model("DeepSeek-V4.1-Flash", "deepseek-v4.1-flash"));
        assert!(same_model("Hy4  flash", "Hy4 flash"));
        assert!(same_model("  GLM-5.3-Flash ", "glm-5.3-flash"));
        assert!(!same_model("Hy4", "Hy4 flash"));
        assert!(!same_model("GLM-5.3", "GLM-5.3-Flash"));
    }

    #[test]
    fn blank_never_matches() {
        assert!(!same_model("", ""));
        assert!(!same_model("   ", "Hy4 flash"));
    }

    #[test]
    fn contains_model_matches_exact_names_only() {
        let items = vec![
            wb::ModelItem {
                name: "Hy4 flash".into(),
                credits: "0.00x".into(),
                badge: "限时免费".into(),
                selected: false,
            },
            wb::ModelItem {
                name: "GLM-5.3".into(),
                credits: "0.69x".into(),
                badge: "订阅优先".into(),
                selected: true,
            },
        ];
        assert!(contains_model(&items, "glm-5.3"));
        assert!(contains_model(&items, "HY4 FLASH"));
        assert!(!contains_model(&items, "GLM-5.3-Flash"));
        assert!(!contains_model(&[], "Hy4 flash"));
    }
}
