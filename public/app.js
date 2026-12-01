const $ = (id) => document.getElementById(id);
const state = { experts: [], config: { expert: '', prompts: [] }, runs: [], env: {}, busy: false, pollTimer: null, lastRendered: '', firstLoad: true, loop: {}, version: '' };

function toast(msg, ms = 2800) {
  const el = $('toast');
  el.textContent = msg;
  el.hidden = false;
  clearTimeout(el._t);
  el._t = setTimeout(() => { el.hidden = true; }, ms);
}

function fmtTime(ts) {
  const d = new Date(ts);
  const now = new Date();
  const hm = d.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' });
  if (d.toDateString() === now.toDateString()) return hm;
  return d.toLocaleDateString('zh-CN', { month: '2-digit', day: '2-digit' }) + ' ' + hm;
}

function fmtDur(ms) {
  if (!ms) return '';
  return ms < 60000 ? (ms / 1000).toFixed(1) + 's' : Math.floor(ms / 60000) + 'm' + Math.round((ms % 60000) / 1000) + 's';
}

function esc(s) {
  return String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
}

function renderStatus() {
  const { running, cdp, port, installed } = state.env || {};
  const app = $('pill-app');
  if (!installed) {
    app.className = 'pill bad';
    app.innerHTML = '<i></i>未找到 WorkBuddy';
  } else {
    app.className = 'pill ' + (running ? 'ok' : 'bad');
    app.innerHTML = '<i></i>' + (running ? 'WorkBuddy 已启动' : 'WorkBuddy 未启动');
  }
  // 鼠标悬停能看到「到底是怎么判断出来的」，换电脑排查时不用猜
  const probe = state.env?.probe || {};
  const bits = [];
  if (probe.via) bits.push('判断依据：' + (probe.via === 'cdp' ? '调试端口在线' : probe.via));
  if (probe.process === false) bits.push('进程探测未命中');
  if (probe.conclusive === false) bits.push('进程探测不可用');
  if (probe.errors?.length) bits.push(...probe.errors);
  app.title = bits.length ? bits.join('\n') : 'WorkBuddy 运行状态';
  const c = $('pill-cdp');
  c.className = 'pill ' + (cdp ? 'ok' : 'bad');
  c.innerHTML = '<i></i>' + (cdp ? '自动化通道就绪 :' + port : '自动化通道未开启');
}

let exeBannerDismissed = false;

function syncExeBanner() {
  const env = state.env || {};
  const box = $('exe-banner');
  if (env.installed) { box.hidden = true; exeBannerDismissed = false; return; }
  if (exeBannerDismissed) return;
  box.hidden = false;
  const inp = $('exe-path');
  if (document.activeElement !== inp) inp.value = env.exePath || state.config.workbuddyExe || '';
}

async function detectExe(quiet) {
  try {
    const r = await api('/api/detect-exe', { method: 'POST' });
    if (r.ok) {
      $('exe-banner').hidden = true;
      toast('已找到 WorkBuddy：' + r.exePath);
      await refresh();
      return true;
    }
    $('exe-banner').hidden = false;
    if (!quiet) toast('自动检测没找到，请点「浏览…」手动选 WorkBuddy.exe');
    return false;
  } catch (e) { if (!quiet) toast('检测失败：' + e.message); return false; }
}

async function pickExe() {
  try {
    const r = await api('/api/pick-exe', { method: 'POST' });
    if (r.ok) {
      $('exe-banner').hidden = true;
      toast('已设置 WorkBuddy 路径');
      await refresh();
    } else if (!r.cancelled) {
      toast('没有选中文件');
    }
  } catch (e) { toast('选择失败：' + e.message); }
}

async function saveExePath() {
  const p = $('exe-path').value.trim();
  if (!p) return detectExe(false);
  try {
    await api('/api/config', { method: 'POST', body: JSON.stringify({ workbuddyExe: p }) });
    const ok = await detectExe(true);
    if (!ok) toast('这个路径下没找到 WorkBuddy.exe，检查一下');
  } catch (e) { toast('保存失败：' + e.message); }
}

function fillExperts() {
  const dl = $('expert-list');
  dl.innerHTML = '';
  for (const e of state.experts) {
    const o = document.createElement('option');
    o.value = e.query || e.name;
    o.label = e.name + (e.profession ? ' · ' + e.profession : '') + (e.version ? ' (v' + e.version + ')' : '');
    dl.appendChild(o);
  }
  const input = $('expert-input');
  if (state.firstLoad) {
    input.value = state.config.expert || (state.experts.find(e => e.query === state.config.expert)?.query) || state.experts[0]?.query || '';
  }
}

function renderChips() {
  const box = $('prompt-chips');
  box.innerHTML = '';
  const prompts = Array.isArray(state.config.prompts) ? state.config.prompts : [];
  if (!prompts.length) {
    box.innerHTML = '<span class="muted" style="font-size:12px">还没有常用语句，写好一条后点右上角保存。</span>';
    return;
  }
  $('chips-count').textContent = prompts.length ? '(' + prompts.length + ')' : '';
  const clearBtn = $('btn-clear-prompts');
  if (clearBtn) clearBtn.hidden = !prompts.length;
  for (const p of prompts) {
    const row = document.createElement('div');
    row.className = 'chip-row';
    const b = document.createElement('button');
    b.className = 'chip';
    b.type = 'button';
    b.textContent = p;
    b.title = '点击填入测试语句';
    b.onclick = () => { $('prompt').value = p; $('prompt').focus(); };
    const del = document.createElement('button');
    del.className = 'chip-del';
    del.type = 'button';
    del.textContent = '×';
    del.title = '删除这条常用语句';
    del.onclick = (e) => { e.stopPropagation(); removePrompt(p); };
    row.appendChild(b);
    row.appendChild(del);
    box.appendChild(row);
  }
}

async function removePrompt(p) {
  const prompts = (state.config.prompts || []).filter(x => x !== p);
  try {
    await api('/api/config', { method: 'POST', body: JSON.stringify({ prompts }) });
    state.config.prompts = prompts;
    renderChips();
    toast('已删除这条常用语句');
  } catch (e) { toast('删除失败：' + e.message); }
}

async function clearPrompts() {
  const n = (state.config.prompts || []).length;
  if (!n) return;
  if (!confirm('清空全部 ' + n + ' 条常用语句？')) return;
  try {
    await api('/api/config', { method: 'POST', body: JSON.stringify({ prompts: [] }) });
    state.config.prompts = [];
    renderChips();
    toast('常用语句已清空');
  } catch (e) { toast('清空失败：' + e.message); }
}

function statusBadge(run) {
  if (run.status === 'running') return '<span class="badge running">运行中</span>';
  if (run.status === 'done') return '<span class="badge done">完成</span>';
  return '<span class="badge error">失败</span>';
}

function renderRuns() {
  const key = JSON.stringify(state.runs.map(r => [r.id, r.status, r.step, r.stage, (r.answer || '').length, r.error]));
  if (key === state.lastRendered) return;
  state.lastRendered = key;

  const box = $('runs');
  box.innerHTML = '';
  const runs = state.runs || [];
  $('empty').hidden = runs.length > 0;
  $('run-count').textContent = runs.length ? runs.length + ' 条记录' : '';

  for (const run of runs) {
    const card = document.createElement('div');
    card.className = 'run-card ' + (run.status === 'running' ? 'running' : run.status === 'error' ? 'error' : '');
    const dur = run.ms ? fmtDur(run.ms) : (run.status === 'running' && run.startedAt ? '已 ' + Math.round((Date.now() - run.startedAt) / 1000) + 's' : '');

    let bodyHtml = `
      <div class="block-label">测试语句</div>
      <div class="q-text">${esc(run.prompt)}</div>`;

    if (run.status === 'running') {
      const stage = run.stage ? ' · ' + run.stage : '';
      bodyHtml += `<div class="steps"><span class="dotpulse"></span>${esc(run.stepText || '运行中…')}${esc(stage)}</div>`;
    } else if (run.status === 'error') {
      bodyHtml += `<div class="err-box">${esc(run.stepText || '失败')}：${esc(run.error || '未知错误')}</div>`;
      if (run.hint) bodyHtml += `<div class="hint-box">💡 ${esc(run.hint)}</div>`;
      bodyHtml += `<div class="run-actions"><button class="btn small" data-reuse="${run.id}">复用这条语句</button><button class="btn small ghost" data-del="${run.id}">删除</button></div>`;
    } else {
      bodyHtml += `<div class="block-label">专家回答</div>
        <div class="a-text ${run.answer ? '' : 'empty'}">${esc(run.answer || '（空）')}</div>
        <div class="run-actions">
          <button class="btn small" data-copy="${run.id}">复制回答</button>
          <button class="btn small" data-reveal="1">在 WorkBuddy 中查看</button>
          <button class="btn small" data-reuse="${run.id}">复用这条语句</button>
          ${run.shot ? '<a class="btn small" href="' + run.shot + '?t=' + run.finishedAt + '" target="_blank" rel="noreferrer">看界面截图</a>' : ''}
          <button class="btn small ghost" data-del="${run.id}">删除</button>
        </div>`;
    }

    card.innerHTML = `
      <div class="run-head">
        <div class="run-title">${esc(run.expert)}</div>
        ${statusBadge(run)}
        <div class="run-meta"><span>${fmtTime(run.startedAt)}</span>${dur ? '<span>·</span><span>' + dur + '</span>' : ''}</div>
      </div>
      <div class="run-body">${bodyHtml}</div>`;
    box.appendChild(card);
  }
}

async function api(path, opts = {}) {
  const res = await fetch(path, { headers: { 'Content-Type': 'application/json' }, ...opts });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const err = new Error(data.error || ('HTTP ' + res.status));
    err.status = res.status;
    err.data = data;
    throw err;
  }
  return data;
}

async function refresh() {
  try {
    const data = await api('/api/state');
    state.env = data.env;
    state.experts = data.experts || [];
    state.config = data.config || state.config;
    state.runs = data.runs || [];
    state.busy = data.busy;
    state.loop = data.loop || {};
    state.version = data.version || '';
    $('app-version').textContent = state.version && state.version !== '0.0.0' ? 'v' + state.version : '';
    renderStatus();
    syncLoopUI();
    syncExeBanner();
    fillExperts();
    if (state.firstLoad) { renderChips(); state.firstLoad = false; }
    renderRuns();
    const running = state.runs.some(r => r.status === 'running') || state.busy;
    setRunning(running);
    schedule(running ? 1200 : 4000);
  } catch (e) {
    toast('连不上本地服务：' + e.message);
    schedule(3000);
  }
}

function schedule(ms) {
  clearTimeout(state.pollTimer);
  state.pollTimer = setTimeout(refresh, ms);
}

function setRunning(on) {
  const btn = $('btn-run');
  btn.classList.toggle('loading', on);
  btn.disabled = on;
  btn.querySelector('.run-label').textContent = on ? '测试运行中…' : '开始测试';
  btn.querySelector('.spinner').hidden = !on;
  const cancel = $('btn-cancel');
  if (cancel) cancel.hidden = !on;
  $('run-hint').textContent = on
    ? 'WorkBuddy 正在生成回复，完成后会自动取回答案…'
    : '会在 WorkBuddy 里新开一个对话，结果同时显示在右侧（Ctrl/⌘ + Enter 快捷发送）';
}

async function doRun() {
  const expert = $('expert-input').value.trim();
  const prompt = $('prompt').value.trim();
  if (!expert) return toast('请先填写专家名字（市场里显示的那个）');
  if (!prompt) return toast('请先填写测试语句');
  setRunning(true);
  try {
    await api('/api/run', { method: 'POST', body: JSON.stringify({ expert, prompt }) });
    await api('/api/config', { method: 'POST', body: JSON.stringify({ expert }) }).catch(() => {});
    toast('已开始测试，正在驱动 WorkBuddy…');
    state.lastRendered = '';
    await refresh();
  } catch (e) {
    setRunning(false);
    if (e.status === 412) showBanner('WorkBuddy 的自动化通道没开（需要用调试端口启动一次）。', '立即重启');
    toast(e.message);
  }
}

function showBanner(text, actionText = '立即重启') {
  $('banner').hidden = false;
  $('banner-text').textContent = text;
  $('banner-action').textContent = actionText;
}

async function restartWorkBuddy() {
  const btns = [$('btn-restart'), $('banner-action')].filter(Boolean);
  btns.forEach(b => { b.disabled = true; b.dataset.t = b.textContent; b.textContent = '重启中…'; });
  try {
    const r = await api('/api/restart', { method: 'POST' });
    if (r.ok) { $('banner').hidden = true; toast('WorkBuddy 已带自动化通道重启（端口 ' + r.port + '）'); }
    else showBanner('重启了 WorkBuddy，但调试端口没起来，请稍等几秒再点一次。');
    await refresh();
  } catch (e) {
    toast('重启失败：' + e.message);
  } finally {
    btns.forEach(b => { b.disabled = false; b.textContent = b.dataset.t || '重启 WorkBuddy'; });
  }
}

async function savePrompt() {
  const p = $('prompt').value.trim();
  if (!p) return toast('先写一条测试语句');
  const prompts = [p, ...(state.config.prompts || []).filter(x => x !== p)].slice(0, 12);
  try {
    await api('/api/config', { method: 'POST', body: JSON.stringify({ prompts }) });
    state.config.prompts = prompts;
    renderChips();
    toast('已存为常用语句');
  } catch (e) { toast('保存失败：' + e.message); }
}

document.addEventListener('click', async (ev) => {
  const t = ev.target.closest('[data-copy],[data-del],[data-reuse],[data-reveal]');
  if (!t) return;
  if (t.dataset.copy) {
    const run = state.runs.find(r => r.id === t.dataset.copy);
    if (run) {
      try { await navigator.clipboard.writeText(run.answer || ''); toast('回答已复制'); }
      catch { toast('复制失败，可手动选中文本'); }
    }
  } else if (t.dataset.del) {
    await api('/api/run?id=' + encodeURIComponent(t.dataset.del), { method: 'DELETE' });
    state.runs = state.runs.filter(r => r.id !== t.dataset.del);
    state.lastRendered = '';
    renderRuns();
  } else if (t.dataset.reuse) {
    const run = state.runs.find(r => r.id === t.dataset.reuse);
    if (run) { $('prompt').value = run.prompt; $('prompt').focus(); toast('已填入这条语句'); }
  } else if (t.dataset.reveal) {
    await api('/api/reveal', { method: 'POST' }).catch(() => {});
  }
});

// ---------- 自动循环 ----------
function fmtAgo(ts) {
  if (!ts) return '';
  const s = Math.round((Date.now() - ts) / 1000);
  if (s < 60) return s + ' 秒前';
  if (s < 3600) return Math.round(s / 60) + ' 分钟前';
  return Math.round(s / 3600) + ' 小时前';
}

function syncLoopUI() {
  const loop = state.loop || {};
  const btn = $('auto-toggle');
  const box = btn.closest('.auto-box');
  const on = !!loop.enabled;
  btn.classList.toggle('on', on);
  btn.textContent = on ? '自动循环中 · 点击停止' : '开启自动循环';
  box.classList.toggle('on', on);
  if (document.activeElement !== $('auto-interval') && loop.intervalMin) $('auto-interval').value = loop.intervalMin;

  let text = '未开启：打开后每隔指定分钟数自己跑一轮，不用点按钮';
  if (loop.enabled) {
    const parts = [];
    parts.push('每 ' + (loop.intervalMin || Math.round((loop.intervalSec || 300) / 60)) + ' 分钟跑一轮');
    if (loop.nextRunAt) {
      const left = Math.max(0, Math.round((loop.nextRunAt - Date.now()) / 1000));
      const m = Math.floor(left / 60), s = left % 60;
      parts.push('下次 ' + (m ? m + ' 分 ' : '') + s + ' 秒后');
    }
    if (loop.count) parts.push('已跑 ' + loop.count + ' 轮');
    if (loop.lastTriggerAt) parts.push('上次 ' + fmtAgo(loop.lastTriggerAt));
    if (loop.note) parts.push(loop.note);
    text = parts.join(' · ');
  }
  $('auto-status').textContent = text;
}

async function pushLoop(enabled, quiet) {
  const body = {
    enabled,
    intervalMin: Number($('auto-interval').value) || 5,
    expert: $('expert-input').value.trim(),
    prompt: $('prompt').value,
  };
  if (enabled && !body.prompt.trim()) { toast('先写一条测试语句，自动循环才知道要发什么'); return; }
  if (enabled && !body.expert) { toast('先填专家名字'); return; }
  try {
    const r = await api('/api/loop', { method: 'POST', body: JSON.stringify(body) });
    state.loop = r.loop || {};
    syncLoopUI();
    if (!quiet) toast(enabled ? '自动循环已开启' : '自动循环已关闭');
    state.lastRendered = '';
    await refresh();
  } catch (e) {
    toast('设置失败：' + e.message);
  }
}

$('auto-toggle').onclick = () => pushLoop(!state.loop?.enabled);
$('auto-interval').onchange = () => pushLoop(!!state.loop?.enabled, true);

$('btn-run').onclick = doRun;
$('btn-cancel').onclick = async () => {
  try {
    await api('/api/cancel', { method: 'POST' });
    toast('已请求取消，正在收尾…');
    state.lastRendered = '';
    await refresh();
  } catch (e) { toast('取消失败：' + e.message); }
};
$('btn-restart').onclick = restartWorkBuddy;
$('banner-action').onclick = restartWorkBuddy;
$('banner-close').onclick = () => { $('banner').hidden = true; };
$('btn-save-prompt').onclick = savePrompt;
$('btn-clear-prompts').onclick = clearPrompts;
$('exe-detect').onclick = () => detectExe(false);
$('exe-browse').onclick = pickExe;
$('exe-close').onclick = () => { $('exe-banner').hidden = true; exeBannerDismissed = true; };
$('exe-path').addEventListener('keydown', (e) => { if (e.key === 'Enter') saveExePath(); });
$('btn-reveal').onclick = () => api('/api/reveal', { method: 'POST' }).catch(() => {});
$('btn-refresh').onclick = async () => {
  await refresh();
  toast('已刷新');
};
$('prompt').addEventListener('keydown', (e) => {
  if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') { e.preventDefault(); doRun(); }
});
$('expert-input').addEventListener('change', () => {
  api('/api/config', { method: 'POST', body: JSON.stringify({ expert: $('expert-input').value.trim() }) }).catch(() => {});
});

(async () => {
  await refresh();
  const env = state.env || {};
  if (!env.running) showBanner('WorkBuddy 没在运行。点这里用「自动化通道」把它启动起来。', '启动 WorkBuddy');
  else if (!env.cdp) showBanner('WorkBuddy 正在运行，但自动化通道没开。重启一次即可（会话记录不会丢）。', '立即重启');
})();
