// WorkBuddy 专家回归测试台 —— 本地服务（127.0.0.1）
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
import { spawn, execFileSync } from 'node:child_process';
import { runTest, StepError } from './lib/automation.mjs';
import { connectPage } from './lib/cdp.mjs';
import { detectWorkBuddyProcess } from './lib/proc.mjs';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.WB_UI_PORT || 8765);
const DATA_DIR = process.env.WB_DATA_DIR || path.join(__dirname, 'data');
const CONFIG_PATH = process.env.WB_CONFIG_PATH || path.join(__dirname, 'config.json');
const RUNS_PATH = path.join(DATA_DIR, 'runs.json');
const SHOT_DIR = path.join(DATA_DIR, 'shots');
const EXPERTS_ROOT = path.join(os.homedir(), '.workbuddy', 'plugins', 'marketplaces', 'experts', 'plugins');

fs.mkdirSync(path.dirname(RUNS_PATH), { recursive: true });
fs.mkdirSync(SHOT_DIR, { recursive: true });

const LOG_PATH = path.join(DATA_DIR, 'server.log');
function logLine(...args) {
  const line = '[' + new Date().toISOString() + '] ' + args.map(a => typeof a === 'string' ? a : JSON.stringify(a)).join(' ');
  try { fs.appendFileSync(LOG_PATH, line + '\n'); } catch {}
  console.log(line);
}

function readConfig() {
  try { return JSON.parse(fs.readFileSync(CONFIG_PATH, 'utf8')); } catch { return { expert: '', prompts: [], cdpPort: 9333, workbuddyExe: 'C:\\Program Files\\WorkBuddy\\WorkBuddy.exe' }; }
}
function writeConfig(cfg) { fs.writeFileSync(CONFIG_PATH, JSON.stringify(cfg, null, 2)); }

let runs = [];
try { runs = JSON.parse(fs.readFileSync(RUNS_PATH, 'utf8')); } catch { runs = []; }
// 上次服务异常退出时残留的“运行中”记录，标记为中断
for (const r of runs) {
  if (r.status === 'running') {
    r.status = 'error';
    r.error = r.error || '服务重启，任务被中断';
    r.stepText = '已中断';
    r.finishedAt = r.finishedAt || Date.now();
  }
}
// 记录和截图都留个上限，长期挂自动循环不会把磁盘堆满
const RUNS_LIMIT = 200;
const SHOTS_LIMIT = 200;

// 清掉「记录已经没了」的孤儿截图，再按数量上限从旧到新删
function pruneShots() {
  try {
    const keep = new Set();
    for (const r of runs) if (r.shot) keep.add(path.basename(r.shot));
    const entries = [];
    for (const f of fs.readdirSync(SHOT_DIR)) {
      if (!f.toLowerCase().endsWith('.png')) continue;
      try { entries.push({ f, mtime: fs.statSync(path.join(SHOT_DIR, f)).mtimeMs }); } catch {}
    }
    entries.sort((a, b) => b.mtime - a.mtime);
    let kept = 0;
    for (const e of entries) {
      const orphan = !keep.has(e.f);
      if (orphan || kept >= SHOTS_LIMIT) {
        try { fs.unlinkSync(path.join(SHOT_DIR, e.f)); } catch {}
        continue;
      }
      kept += 1;
    }
  } catch {}
}

let saveTimer = null;
function saveRuns() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    try {
      if (runs.length > RUNS_LIMIT) runs.splice(RUNS_LIMIT); // 内存里也别无限增长
      fs.writeFileSync(RUNS_PATH, JSON.stringify(runs, null, 2));
    } catch (e) { console.error('save runs failed', e.message); }
    pruneShots();
  }, 300);
}

function listExperts() {
  const out = [];
  try {
    for (const key of fs.readdirSync(EXPERTS_ROOT)) {
      const pj = path.join(EXPERTS_ROOT, key, '.codebuddy-plugin', 'plugin.json');
      if (!fs.existsSync(pj)) continue;
      try {
        const j = JSON.parse(fs.readFileSync(pj, 'utf8'));
        const zh = j.displayName?.zh || j.displayName?.en || key;
        out.push({
          key,
          name: zh,
          query: j.profession?.zh || zh,
          en: j.displayName?.en || '',
          version: j.version || '',
          profession: j.profession?.zh || '',
          description: (j.displayDescription?.zh || j.description || '').slice(0, 160),
          agent: j.agentName || (Array.isArray(j.agents) ? path.basename(j.agents[0] || '', '.md') : ''),
        });
      } catch {}
    }
  } catch {}
  out.sort((a, b) => a.name.localeCompare(b.name, 'zh'));
  return out;
}

async function checkEnv() {
  const cfg = readConfig();
  const port = Number(cfg.cdpPort) || 9333;
  let cdp = false, title = '';
  try {
    const res = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(2500) });
    const list = await res.json();
    // 不同版本的 WorkBuddy 可能把页面暴露成 page / webview，都算调试通道就绪
    const page = list.find(t => t.type === 'page')
      || list.find(t => t.type === 'webview')
      || list.find(t => t.webSocketDebuggerUrl);
    cdp = !!page;
    title = page?.title || '';
  } catch {}
  const exe = findWorkBuddyExe();
  const proc = detectWorkBuddyProcess();
  // 调试端口能连上，就一定是活着的：进程探测被任务管理器/安全策略挡住时不能谎报「未启动」
  const running = cdp || proc.running || exe.source === '正在运行的 WorkBuddy';
  return {
    cdp, running, port, appTitle: title,
    exePath: exe.path, exeSource: exe.source, installed: !!exe.path,
    probe: {
      process: proc.running,
      via: proc.via || (cdp ? 'cdp' : ''),
      conclusive: proc.conclusive || cdp,
      errors: proc.errors.slice(0, 3),
    },
  };
}

const WB_EXE_HINTS = [
  () => path.join(process.env['ProgramFiles'] || 'C:\\Program Files', 'WorkBuddy', 'WorkBuddy.exe'),
  () => path.join(process.env['ProgramFiles(x86)'] || 'C:\\Program Files (x86)', 'WorkBuddy', 'WorkBuddy.exe'),
  () => path.join(process.env['LOCALAPPDATA'] || '', 'Programs', 'WorkBuddy', 'WorkBuddy.exe'),
  () => path.join(process.env['APPDATA'] || '', '..', 'Local', 'Programs', 'WorkBuddy', 'WorkBuddy.exe'),
];

function regQueryValue(key) {
  try {
    const out = execFileSyncSafe('reg', ['query', key, '/ve']);
    const m = out.match(/REG_SZ\s+(.+?)\s*$/m);
    if (!m) return '';
    let v = m[1].trim();
    if (v.startsWith('"')) {
      const end = v.indexOf('"', 1);
      v = end > 0 ? v.slice(1, end) : v.slice(1);
    } else {
      v = v.split(' ')[0];
    }
    return v;
  } catch { return ''; }
}

function execFileSyncSafe(cmd, args) {
  try {
    return execFileSync(cmd, args, { encoding: 'utf8', windowsHide: true, timeout: 8000 });
  } catch { return ''; }
}

function processExePath() {
  const out = execFileSyncSafe('powershell', ['-NoProfile', '-NonInteractive', '-Command', "(Get-Process -Name 'WorkBuddy*' -ErrorAction SilentlyContinue | Where-Object { $_.Path } | Select-Object -First 1).Path"]);
  return (out || '').trim();
}

// WorkBuddy 进程探测（实现在 lib/proc.mjs，可单独测试）

let WB_EXE_CACHE = { path: '', source: '', at: 0 };
function findWorkBuddyExe(force = false) {
  const cfg = readConfig();
  if (!force && WB_EXE_CACHE.path && Date.now() - WB_EXE_CACHE.at < 30000) return WB_EXE_CACHE;

  const candidates = [];
  if (cfg.workbuddyExe) candidates.push({ p: cfg.workbuddyExe, from: '设置里填的路径' });
  candidates.push({ p: regQueryValue('HKCR\\workbuddy\\shell\\open\\command'), from: '系统注册的 workbuddy:// 打开方式' });
  candidates.push({ p: regQueryValue('HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\WorkBuddy.exe'), from: '注册表 App Paths' });
  candidates.push({ p: regQueryValue('HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths\\WorkBuddy.exe'), from: '注册表 App Paths' });
  for (const h of WB_EXE_HINTS) { try { candidates.push({ p: h(), from: '常见安装目录' }); } catch {} }
  candidates.push({ p: processExePath(), from: '正在运行的 WorkBuddy' });

  for (const c of candidates) {
    if (!c.p) continue;
    try {
      if (fs.existsSync(c.p) && /WorkBuddy\.exe$/i.test(c.p)) {
        WB_EXE_CACHE = { path: c.p, source: c.from, at: Date.now() };
        return WB_EXE_CACHE;
      }
    } catch {}
  }
  WB_EXE_CACHE = { path: '', source: '', at: Date.now() };
  return WB_EXE_CACHE;
}

function launchWorkBuddy() {
  const cfg = readConfig();
  const found = findWorkBuddyExe(true);
  if (!found.path) {
    const err = new Error('没有找到 WorkBuddy 的安装位置');
    err.code = 'NO_WORKBUDDY';
    throw err;
  }
  const exe = found.path;
  const port = cfg.cdpPort || 9333;
  const env = { ...process.env };
  delete env.ELECTRON_RUN_AS_NODE; // 关键：否则 Electron 会跑成 node，界面闪退
  const child = spawn(exe, [`--remote-debugging-port=${port}`], { detached: true, stdio: 'ignore', env, windowsHide: true });
  child.unref();
  return { spawned: true, pid: child.pid, port };
}

function killWorkBuddy() {
  return new Promise((resolve) => {
    const env = { ...process.env };
    delete env.ELECTRON_RUN_AS_NODE;
    const p = spawn('taskkill', ['/IM', 'WorkBuddy.exe', '/F'], { stdio: 'ignore', env, windowsHide: true });
    p.on('exit', () => resolve(true));
    p.on('error', () => resolve(false));
  });
}

const sleep = (ms) => new Promise(r => setTimeout(r, ms));
async function waitPort(port, timeoutMs = 40000) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    try {
      const res = await fetch(`http://127.0.0.1:${port}/json/list`, { signal: AbortSignal.timeout(1500) });
      if (res.ok) return true;
    } catch {}
    await sleep(1000);
  }
  return false;
}

let busy = false;
let currentRun = null;
let abortFlag = false;

// 版本号：优先用桌面壳透传的（打包后也不会丢），其次找 version.json / package.json。
// 之前只读 __dirname/version.json，而 tauri.conf.json 的 resources 里漏了它，
// 于是装到别的电脑上界面一直显示 v0.0.0。
const APP_VERSION = (() => {
  if (process.env.WB_APP_VERSION) return String(process.env.WB_APP_VERSION).trim();
  const candidates = [
    path.join(__dirname, 'version.json'),
    path.join(__dirname, '..', 'version.json'),
  ];
  for (const c of candidates) {
    try {
      const v = JSON.parse(fs.readFileSync(c, 'utf8')).version;
      if (v) return String(v);
    } catch {}
  }
  try {
    const v = JSON.parse(fs.readFileSync(path.join(__dirname, 'package.json'), 'utf8')).version;
    if (v) return String(v);
  } catch {}
  return '0.0.0';
})();

// ---------------- 自动循环 ----------------
const LOOP = {
  enabled: false, mode: 'interval', intervalSec: 300,
  expert: '', prompt: '', count: 0, failures: 0,
  lastTriggerAt: 0, nextRunAt: 0, note: '', pending: false,
  watcher: null, timer: null, debounce: null,
};

function loopPublic() {
  return {
    enabled: LOOP.enabled, mode: LOOP.mode, intervalSec: LOOP.intervalSec,
    intervalMin: Math.max(1, Math.round(LOOP.intervalSec / 60)),
    count: LOOP.count, lastTriggerAt: LOOP.lastTriggerAt, nextRunAt: LOOP.nextRunAt,
    note: LOOP.note, waiting: LOOP.pending,
  };
}

function clearLoop() {
  if (LOOP.timer) { clearTimeout(LOOP.timer); LOOP.timer = null; }
  LOOP.nextRunAt = 0;
}

function scheduleInterval() {
  if (!LOOP.enabled || LOOP.mode !== 'interval') return;
  if (LOOP.timer) clearTimeout(LOOP.timer);
  LOOP.nextRunAt = Date.now() + LOOP.intervalSec * 1000;
  logLine('[loop] schedule next in', LOOP.intervalSec, 's =', Math.round(LOOP.intervalSec / 60), 'min');
  LOOP.timer = setTimeout(() => { LOOP.timer = null; LOOP.nextRunAt = 0; triggerLoop('定时'); }, LOOP.intervalSec * 1000);
}

async function triggerLoop(reason) {
  if (!LOOP.enabled) return;
  if (busy) { LOOP.pending = true; LOOP.note = '正在跑，等这次结束自动补一轮'; return; }
  const cfg = readConfig();
  const prompt = (LOOP.prompt || '').trim();
  const expert = (LOOP.expert || cfg.expert || '').trim();
  if (!prompt) { LOOP.note = '没有测试语句，自动循环暂停'; return; }
  LOOP.pending = false;
  LOOP.count += 1;
  LOOP.lastTriggerAt = Date.now();
  LOOP.note = '第 ' + LOOP.count + ' 轮（' + reason + '）';
  logLine('[loop] trigger', reason, 'count=' + LOOP.count, 'mode=' + LOOP.mode);
  try {
    await startRun({
      expert, prompt, auto: reason,
      onDone: (r) => {
        logLine('[loop] run done', r.status, 'enabled=' + LOOP.enabled, 'mode=' + LOOP.mode, 'pending=' + LOOP.pending);
        if (!LOOP.enabled) return;
        if (r.status === 'error') {
          if (/取消/.test(r.error || '')) { LOOP.note = '已取消，自动循环继续待命'; }
          else {
            LOOP.failures += 1;
            if (LOOP.failures >= 3) {
              LOOP.enabled = false;
              LOOP.note = '连续 3 轮失败，自动循环已停止（' + (r.error || '') + '）';
              clearLoop();
              return;
            }
            LOOP.note = '本轮失败（' + LOOP.failures + '/3），稍后重试';
          }
        } else {
          LOOP.failures = 0;
        }
        if (LOOP.pending) { LOOP.pending = false; setTimeout(() => triggerLoop('补跑'), 1500); return; }
        scheduleInterval();
      },
    });
  } catch (e) {
    LOOP.note = '触发失败：' + (e?.message || e);
  }
}

// 看门狗：万一自动化卡住，超过「超时时间 + 90 秒」自动中断，避免界面永远停在“测试运行中”
setInterval(() => {
  if (!busy || !currentRun) return;
  const cfg = readConfig();
  const limitMs = ((cfg.timeoutSec || 300) + 90) * 1000;
  if (Date.now() - currentRun.startedAt > limitMs) {
    console.error('[wb-ui] watchdog: run', currentRun.id, 'timeout, aborting');
    abortFlag = true;
    currentRun.error = '超过 ' + Math.round(limitMs / 1000) + ' 秒仍未完成，已自动中断';
    currentRun.hint = 'WorkBuddy 可能卡住了：可以点「取消」，再手动看一眼 WorkBuddy 的状态';
  }
}, 10000).unref?.();

function sendJson(res, code, obj) {
  const body = JSON.stringify(obj);
  res.writeHead(code, { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' });
  res.end(body);
}

async function readBody(req) {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const raw = Buffer.concat(chunks).toString('utf8').trim();
  return raw ? JSON.parse(raw) : {};
}

async function startRun({ expert, prompt, auto = '', onDone = null }) {
  const cfg = readConfig();
  const cfgPort = Number(cfg.cdpPort) || 9333;
  const id = 'r' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
  const run = {
    id, expert, prompt, auto,
    status: 'running', step: 'connect', stepText: '连接 WorkBuddy…',
    startedAt: Date.now(), finishedAt: null, answer: '', ms: 0,
    error: '', hint: '', conversation: '', shot: '',
  };
  runs.unshift(run);
  saveRuns();

  const STEP_TEXT = {
    connect: '连接 WorkBuddy 渲染进程',
    idle: '等待上一次生成结束',
    'open-experts': '打开专家市场',
    search: '搜索专家',
    'open-detail': '打开专家详情',
    summon: '召唤专家',
    fill: '填入测试语句',
    send: '发送消息',
    wait: '等待专家回复',
    collect: '取回回答',
  };

  busy = true;
  abortFlag = false;
  currentRun = run;
  (async () => {
    try {
      const res = await runTest({
        expert, prompt,
        port: Number(cfg.cdpPort) || 9333,
        timeoutMs: (cfg.timeoutSec || 300) * 1000,
        signal: () => abortFlag,
        log: (m) => { run.logs = [...(run.logs || []).slice(-40), m]; saveRuns(); },
        onStep: (s) => { run.step = s; run.stepText = STEP_TEXT[s] || s; saveRuns(); },
        onStage: (stage) => { run.stage = stage; saveRuns(); },
      });
      run.status = 'done';
      run.answer = res.answer;
      run.ms = res.ms;
      run.finishedAt = Date.now();
      run.step = 'done';
      run.stepText = '完成';
      try {
        run.conversation = await captureConversationTitle(cfgPort);
        run.shot = await captureScreenshot(id, cfgPort);
      } catch {}
    } catch (e) {
      run.status = 'error';
      run.finishedAt = Date.now();
      run.step = e instanceof StepError ? e.step : 'unknown';
      run.stepText = '失败';
      run.error = e?.message || String(e);
      run.hint = e instanceof StepError ? (e.hint || '') : '';
      try { run.shot = await captureScreenshot(id, cfgPort); } catch {}
    } finally {
      busy = false;
      currentRun = null;
      abortFlag = false;
      saveRuns();
      try { onDone && onDone(run); } catch (err) { console.error('[loop] onDone error', err); }
    }
  })();

  return run;
}

async function captureConversationTitle(port) {
  const wb = await connectPage(port);
  try {
    const t = await wb.evaluate("(function(){ const el=document.querySelector('[class*=conversation-title],[class*=ConversationTitle],h1'); return el? (el.innerText||'').trim() : document.title; })()");
    wb.close();
    return (t || '').slice(0, 80);
  } catch { try { wb.close(); } catch {} return ''; }
}

async function captureScreenshot(id, port) {
  const wb = await connectPage(port);
  try {
    await wb.send('Page.enable', {});
    const r = await wb.send('Page.captureScreenshot', { format: 'png' });
    const file = path.join(SHOT_DIR, id + '.png');
    fs.writeFileSync(file, Buffer.from(r.data, 'base64'));
    wb.close();
    return '/shots/' + id + '.png';
  } catch { try { wb.close(); } catch {} return ''; }
}

const MIME = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.png': 'image/png', '.svg': 'image/svg+xml',
  '.json': 'application/json; charset=utf-8', '.ico': 'image/x-icon',
};

const server = http.createServer(async (req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1');
  const p = url.pathname;
  try {
    if (p === '/api/state') {
      const cfg = readConfig();
      return sendJson(res, 200, {
        env: await checkEnv(),
        experts: listExperts(),
        config: { expert: cfg.expert || '', prompts: cfg.prompts || [], workbuddyExe: cfg.workbuddyExe || '' },
        runs: runs.slice(0, 30),
        busy,
        loop: loopPublic(),
        version: APP_VERSION,
      });
    }
    if (p === '/api/run' && req.method === 'POST') {
      const body = await readBody(req);
      if (!body.prompt || !body.prompt.trim()) return sendJson(res, 400, { error: '测试语句不能为空' });
      if (busy) return sendJson(res, 409, { error: '已有任务在运行中，请稍候' });
      const env = await checkEnv();
      if (!env.cdp) return sendJson(res, 412, { error: 'WorkBuddy 调试端口未开启', needRestart: true });
      LOOP.expert = String(body.expert || readConfig().expert || '').trim();
      LOOP.prompt = body.prompt.trim();
      const run = await startRun({ expert: LOOP.expert, prompt: LOOP.prompt });
      return sendJson(res, 200, { run });
    }
    if (p === '/api/loop' && req.method === 'POST') {
      const body = await readBody(req);
      const min = Number(body.intervalMin);
      if (Number.isFinite(min) && min > 0) LOOP.intervalSec = Math.max(60, Math.round(min * 60));
      else if (Number.isFinite(Number(body.intervalSec)) && Number(body.intervalSec) > 0) LOOP.intervalSec = Math.max(60, Number(body.intervalSec));
      if (body.expert) LOOP.expert = String(body.expert).trim();
      if (body.prompt) LOOP.prompt = String(body.prompt);
      const want = !!body.enabled;
      if (!want) {
        LOOP.enabled = false;
        clearLoop();
        LOOP.note = '已关闭';
      } else if (!LOOP.enabled) {
        LOOP.enabled = true;
        LOOP.count = 0;
        LOOP.failures = 0;
        LOOP.note = '每 ' + Math.round(LOOP.intervalSec / 60) + ' 分钟跑一轮';
        triggerLoop('开启后先跑一轮');
      } else {
        // 已经在跑，只是改间隔 / 改语句
        scheduleInterval();
      }
      return sendJson(res, 200, { ok: true, loop: loopPublic() });
    }
    if (p === '/api/detect-exe' && req.method === 'POST') {
      const found = findWorkBuddyExe(true);
      return sendJson(res, 200, { ok: !!found.path, exePath: found.path, source: found.source, env: await checkEnv() });
    }
    if (p === '/api/pick-exe' && req.method === 'POST') {
      const script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = '请选择 WorkBuddy.exe'; $d.Filter = 'WorkBuddy (WorkBuddy.exe)|WorkBuddy.exe|程序 (*.exe)|*.exe'; $d.CheckFileExists = $true; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $d.FileName }";
      const out = execFileSyncSafe('powershell', ['-NoProfile', '-STA', '-Command', script]);
      const picked = (out || '').trim().split(/\r?\n/).pop() || '';
      if (!picked) return sendJson(res, 200, { ok: false, cancelled: true });
      const cfg = readConfig();
      writeConfig({ ...cfg, workbuddyExe: picked });
      WB_EXE_CACHE = { path: '', source: '', at: 0 };
      return sendJson(res, 200, { ok: true, exePath: picked, env: await checkEnv() });
    }
    if (p === '/api/cancel' && req.method === 'POST') {
      if (!busy) return sendJson(res, 200, { ok: true, cancelled: false });
      abortFlag = true;
      if (currentRun && currentRun.status === 'running') {
        currentRun.step = 'cancel';
        currentRun.stepText = '正在取消…';
      }
      saveRuns();
      return sendJson(res, 200, { ok: true, cancelled: true });
    }
    if (p === '/api/run' && req.method === 'DELETE') {
      const id = url.searchParams.get('id');
      const hit = runs.find(r => r.id === id);
      runs = runs.filter(r => r.id !== id);
      if (hit?.shot) {
        try { fs.unlinkSync(path.join(SHOT_DIR, path.basename(hit.shot))); } catch {}
      }
      saveRuns();
      return sendJson(res, 200, { ok: true });
    }
    if (p === '/api/config' && req.method === 'POST') {
      const body = await readBody(req);
      const cfg = readConfig();
      const sanitizePrompts = (v) => {
        if (v && !Array.isArray(v) && Array.isArray(v.value)) v = v.value;
        if (!Array.isArray(v)) return null;
        return v.filter(x => typeof x === 'string' && x.trim()).map(x => x.trim());
      };
      const cleanPrompts = sanitizePrompts(body.prompts);
      const next = {
        ...cfg,
        expert: typeof body.expert === 'string' ? body.expert : cfg.expert,
        prompts: cleanPrompts ?? (Array.isArray(cfg.prompts) ? cfg.prompts : []),
        workbuddyExe: typeof body.workbuddyExe === 'string' ? body.workbuddyExe.trim() : cfg.workbuddyExe,
      };
      WB_EXE_CACHE = { path: '', source: '', at: 0 };
      writeConfig(next);
      return sendJson(res, 200, { ok: true, config: { expert: next.expert, prompts: next.prompts } });
    }
    if (p === '/api/restart' && req.method === 'POST') {
      const cfg = readConfig();
      const port = cfg.cdpPort || 9333;
      const found = findWorkBuddyExe(true);
      if (!found.path) {
        return sendJson(res, 400, { ok: false, error: '没找到 WorkBuddy 的安装位置', needExe: true });
      }
      await killWorkBuddy();
      await sleep(2500);
      const info = launchWorkBuddy();
      const ok = await waitPort(port, 45000);
      return sendJson(res, 200, { ok, port, ...info, env: await checkEnv() });
    }
    if (p === '/api/reveal' && req.method === 'POST') {
      // 把 WorkBuddy 窗口切到前台：优先用 CDP，避免再拉起任何控制台进程
      try {
        const page = await connectPage(Number(readConfig().cdpPort) || 9333);
        await page.send('Page.bringToFront', {});
        page.close();
        return sendJson(res, 200, { ok: true });
      } catch (e) {
        return sendJson(res, 200, { ok: false, error: e?.message || String(e) });
      }
    }
    if (p.startsWith('/shots/')) {
      const file = path.join(SHOT_DIR, path.basename(p));
      if (fs.existsSync(file)) { res.writeHead(200, { 'Content-Type': 'image/png', 'Cache-Control': 'no-store' }); return fs.createReadStream(file).pipe(res); }
      return sendJson(res, 404, { error: 'not found' });
    }
    // 静态文件
    const file = path.join(__dirname, 'public', p === '/' ? 'index.html' : p.replace(/^\//, ''));
    if (file.startsWith(path.join(__dirname, 'public')) && fs.existsSync(file) && fs.statSync(file).isFile()) {
      res.writeHead(200, { 'Content-Type': MIME[path.extname(file)] || 'application/octet-stream', 'Cache-Control': 'no-store' });
      return fs.createReadStream(file).pipe(res);
    }
    sendJson(res, 404, { error: 'not found' });
  } catch (e) {
    sendJson(res, 500, { error: e?.message || String(e) });
  }
});

pruneShots(); // 启动先清一遍历史残留

server.listen(PORT, '127.0.0.1', () => {
  console.log(`[wb-ui] http://127.0.0.1:${PORT}` + (APP_VERSION === '0.0.0' ? '（版本号未读到）' : ' v' + APP_VERSION));
});
