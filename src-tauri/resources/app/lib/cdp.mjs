// 极简 CDP 客户端：连接 WorkBuddy 渲染进程，执行 JS / 截图
//
// 端口不再写死：config.json 的 cdpPort 会一路传进来。
// （之前这里只认环境变量 WB_CDP_PORT，而没人设置过它，改了 cdpPort 就只生效一半。）
const DEFAULT_PORT = 9333;

function resolvePort(port) {
  const n = Number(port ?? process.env.WB_CDP_PORT);
  return Number.isFinite(n) && n > 0 ? n : DEFAULT_PORT;
}

async function listTargets(port) {
  const p = resolvePort(port);
  const res = await fetch(`http://127.0.0.1:${p}/json/list`, { signal: AbortSignal.timeout(5000) });
  if (!res.ok) throw new Error('CDP not reachable: ' + res.status);
  return res.json();
}

// 不同 WorkBuddy 版本暴露的 target 类型不一样：优先主界面，其次 page/webview，最后兜底任意可调试 target
function pickPage(targets) {
  return targets.find(t => t.type === 'page' && /renderer\/index\.html/.test(t.url || ''))
    || targets.find(t => t.type === 'page')
    || targets.find(t => t.type === 'webview')
    || targets.find(t => t.webSocketDebuggerUrl);
}

async function connectPage(port) {
  const targets = await listTargets(port);
  const page = pickPage(targets);
  if (!page) throw new Error('no page target');
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    ws.onopen = resolve;
    ws.onerror = () => reject(new Error('CDP 连接失败：WorkBuddy 可能已关闭'));
  });
  let id = 0;
  let closed = false;
  const pending = new Map();

  const failAll = (reason) => {
    for (const [, p] of pending) p.reject(new Error(reason));
    pending.clear();
  };

  ws.onclose = () => { closed = true; failAll('CDP 连接已关闭（WorkBuddy 被重启或关闭了）'); };
  ws.onerror = () => { closed = true; failAll('CDP 连接出错'); };

  ws.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { resolve, reject } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) reject(new Error(JSON.stringify(msg.error)));
      else resolve(msg.result);
    }
  };

  const send = (method, params = {}, timeoutMs = 30000) => new Promise((resolve, reject) => {
    if (closed) return reject(new Error('CDP 连接已关闭'));
    const myId = ++id;
    const timer = setTimeout(() => {
      if (pending.has(myId)) {
        pending.delete(myId);
        reject(new Error('CDP 调用超时：' + method));
      }
    }, timeoutMs);
    pending.set(myId, {
      resolve: (v) => { clearTimeout(timer); resolve(v); },
      reject: (e) => { clearTimeout(timer); reject(e); },
    });
    ws.send(JSON.stringify({ id: myId, method, params }));
  });

  const evaluate = async (expression) => {
    const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true, userGesture: true });
    if (r.exceptionDetails) throw new Error('页面脚本出错: ' + JSON.stringify(r.exceptionDetails).slice(0, 300));
    return r.result?.value;
  };
  return { ws, send, evaluate, close: () => { try { closed = true; ws.close(); } catch {} }, target: page };
}

export { listTargets, connectPage, resolvePort };
