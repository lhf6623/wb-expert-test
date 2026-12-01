// WorkBuddy「召唤专家 → 发送测试语句 → 取回回答」自动化核心
import { open } from './wb.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const SEL = {
  searchInput: 'input[placeholder="搜索专家"]',
  editorHost: '.cr-input-editor-host',
  agent: '.cr-agent',
  selfMessage: '.cr-self-message',
};

export class StepError extends Error {
  constructor(step, message, hint) {
    super(message);
    this.name = 'StepError';
    this.step = step;
    this.hint = hint;
  }
}

const PLACEHOLDER_RE = /^(等待模型响应|准备中|思考中|正在(思考|生成|处理|调用|读取|准备)|等待中)/;
const STATUS_LEAD_RE = /^(已完成|已处理|已停止)\s*\d*\s*(s|秒)?\s*/;

async function isRunning(wb) {
  return await wb.evaluate("(function(){ return [...document.querySelectorAll('button')].some(b => ((b.innerText||'').trim() === '停止')); })()");
}

async function waitIdle(wb, timeoutMs, checkAbort) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    checkAbort();
    if (!(await isRunning(wb))) return true;
    await sleep(1000);
  }
  return false;
}

export async function runTest(opts) {
  const {
    expert = '高考志愿专业咨询师',
    prompt,
    port,
    timeoutMs = 5 * 60 * 1000,
    log = () => {},
    onStep = () => {},
    onStage = null,
    signal = () => false,
  } = opts;

  const checkAbort = () => {
    if (signal()) throw new StepError('cancel', '已被手动取消');
  };

  if (!prompt || !prompt.trim()) throw new StepError('args', '测试语句为空');

  const wb = await open({ port });
  const t0 = Date.now();
  try {
    checkAbort();
    onStep('connect');
    log('已连接 WorkBuddy 渲染进程（CDP）');

    // 0. 上一次还在生成就等它结束，避免消息排队
    onStep('idle');
    if (await isRunning(wb)) {
      log('检测到上一个任务仍在生成，等待结束…');
      const ok = await waitIdle(wb, 5 * 60 * 1000, checkAbort);
      if (!ok) throw new StepError('idle', '上一条消息仍在生成，等待超时', '可以点 WorkBuddy 界面上的「停止」后再试');
    }

    // 1. 专家页
    onStep('open-experts');
    const hasSearch = await wb.evaluate(`!!document.querySelector('${SEL.searchInput}')`);
    if (!hasSearch) {
      const clicked = await wb.clickText('专家·技能·连接器');
      if (!clicked) throw new StepError('open-experts', '找不到左侧「专家·技能·连接器」入口', '请确认 WorkBuddy 主窗口正常，或版本界面已变更');
      log('已打开「专家」页');
      const ok = await wb.waitFor(`return !!document.querySelector('${SEL.searchInput}')`, 15000);
      if (!ok) throw new StepError('open-experts', '专家页加载超时');
    }

    // 2. 搜索
    onStep('search');
    await wb.evaluate(`(function(){ [...document.querySelectorAll('[aria-label="清除搜索"]')].forEach(x=>x.click()); })()`);
    await sleep(300);
    checkAbort();
    await wb.setBySelector(SEL.searchInput, expert);
    log('搜索专家：' + expert);
    const nameJson = JSON.stringify(expert);
    const found = await wb.waitFor(
      `return !!window.__wb.findByText(${nameJson}, { exact: true }) || !!window.__wb.findByText(${nameJson}, { exact: false })`,
      20000
    );
    if (!found) {
      const body = await wb.evaluate('document.body.innerText');
      let hint;
      if (body.includes('没有找到') || body.includes('无结果')) {
        hint = '市场里没有搜到这位专家，请检查名字是否与市场里显示的一致';
      } else {
        const m = body.match(/找到\s*\d+\s*位专家[\s\S]{0,600}/);
        const lines = (m ? m[0] : body).split('\n').map(s => s.trim())
          .filter(s => s.length > 1 && s.length < 40 && !/^找到|^付费|^综合|^最热|^最新$/.test(s)).slice(0, 5);
        hint = lines.length
          ? '搜索结果里的卡片标题是：' + lines.join(' / ') + '。把专家名改成卡片上的标题即可。'
          : '搜索结果里没出现该专家卡片，请把专家名改成市场卡片上显示的标题。';
      }
      throw new StepError('search', '未找到专家：' + expert, hint);
    }

    // 3. 打开详情
    onStep('open-detail');
    const hit = await wb.evaluate(`(function(){
      const name = ${nameJson};
      const el = window.__wb.findByText(name, { exact: true }) || window.__wb.findByText(name, { exact: false });
      if (!el) return null;
      window.__wb.clickEl(el);
      return 'ok';
    })()`);
    if (!hit) throw new StepError('open-detail', '点击专家卡片失败');
    const okSummon = await wb.waitFor(
      `return [...document.querySelectorAll('button')].some(b => (b.innerText||'').trim() === '召唤' && window.__wb.visible(b))`,
      15000
    );
    if (!okSummon) throw new StepError('open-detail', '专家详情里没有出现「召唤」按钮', '可能该专家未购买/未上架，或详情结构变化');
    log('已打开专家详情');

    // 4. 召唤
    onStep('summon');
    const summoned = await wb.clickText('召唤');
    if (!summoned) throw new StepError('summon', '点击「召唤」失败');
    const composerReady = await wb.waitFor(
      `return !!document.querySelector('[contenteditable="true"]')`,
      20000
    );
    if (!composerReady) throw new StepError('summon', '召唤后没有找到输入框');
    await sleep(1200);
    log('已召唤专家，进入新任务');

    // 5. 填测试语句（召唤会预填默认提示词，选中后整体覆盖）
    onStep('fill');
    checkAbort();
    const norm = (s) => String(s || '').replace(/\u200b/g, '').replace(/\s+/g, ' ').trim();
    const composerText = () => wb.evaluate("(window.__wb.composer() || {}).innerText || ''");
    const focusComposer = () => wb.evaluate(`(function(){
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
    })()`);
    // 用真正的 Ctrl+A 选中编辑器内容，避免残留预填文本被拼在后面
    const selectAll = async () => {
      await wb.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', modifiers: 2, key: 'a', code: 'KeyA', windowsVirtualKeyCode: 65, nativeVirtualKeyCode: 65, commands: ['selectAll'] });
      await wb.send('Input.dispatchKeyEvent', { type: 'keyUp', modifiers: 2, key: 'a', code: 'KeyA', windowsVirtualKeyCode: 65, nativeVirtualKeyCode: 65 });
    };

    await focusComposer();
    await sleep(200);
    await selectAll();
    await sleep(120);
    await wb.send('Input.insertText', { text: prompt });
    await sleep(400);
    let typed = await composerText();

    if (norm(typed) !== norm(prompt)) {
      // 兜底：全选 + Backspace 清空后再输入一遍
      log('输入框内容和测试语句不一致，清空重填一次');
      await focusComposer();
      await selectAll();
      await wb.send('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Backspace', code: 'Backspace', windowsVirtualKeyCode: 8, nativeVirtualKeyCode: 8 });
      await wb.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Backspace', code: 'Backspace', windowsVirtualKeyCode: 8, nativeVirtualKeyCode: 8 });
      await sleep(200);
      await wb.send('Input.insertText', { text: prompt });
      await sleep(400);
      typed = await composerText();
    }

    if (norm(typed) !== norm(prompt)) {
      throw new StepError('fill', '输入框内容和测试语句不一致，已中止发送', '输入框里实际是：' + norm(typed).slice(0, 60) + '…');
    }
    log('测试语句已填入输入框（内容已校验）');

    // 6. 发送
    onStep('send');
    const prevAgents = await wb.evaluate(`document.querySelectorAll('${SEL.agent}').length`);
    const sent = await wb.clickSend();
    if (!sent) throw new StepError('send', '点击发送按钮失败');
    const appeared = await wb.waitFor(
      `return document.querySelectorAll('${SEL.agent}').length > ${prevAgents} || (document.body.innerText||'').includes(${JSON.stringify(prompt.slice(0, 20))})`,
      20000
    );
    if (!appeared) throw new StepError('send', '消息似乎没有发出去');
    const sentText = await wb.evaluate("(function(){ const els=[...document.querySelectorAll('.cr-self-bubble')]; const last=els[els.length-1]; return last ? (last.innerText||'').trim() : ''; })()");
    if (sentText && norm(sentText) !== norm(prompt)) {
      log('⚠ 发出的消息和测试语句不完全一致：' + norm(sentText).slice(0, 40));
    }
    log('已发送，等待专家回复…');

    // 7. 等生成结束：以界面上的「已完成 Xs / 已停止」标记为准，文本稳定只作兜底
    onStep('wait');
    const waitStart = Date.now();
    let lastSig = null;
    let stableSince = Date.now();
    let lastStage = '';
    let finished = false;
    let sawMarker = false;

    while (Date.now() - waitStart < timeoutMs) {
      checkAbort();
      const snap = JSON.parse(await wb.evaluate(`(function(){
        const agents = [...document.querySelectorAll('${SEL.agent}')];
        const last = agents[agents.length - 1];
        if (!last) return JSON.stringify({ state: 'none', stage: '', len: 0, content: '' });
        const md = last.querySelector('.cr-agent__content .cr-markdown') || last.querySelector('.cr-agent__content');
        const raw = md ? (md.innerText || '') : '';
        const titleEl = last.querySelector('.cr-collapse__title');
        const statusEl = last.querySelector('.cr-agent__completion-status');
        const title = titleEl ? (titleEl.innerText || '').trim() : '';
        const status = statusEl ? (statusEl.innerText || '').trim() : '';
        const footer = !!last.querySelector('.conversation-finished-footer');
        const marker = title + ' ' + status;
        let state = 'running';
        if (/已停止|已取消/.test(marker)) state = 'aborted';
        else if (footer || /已完成/.test(marker)) state = 'done';
        else if (!title && !status && !footer) state = 'nomarker';
        return JSON.stringify({ state, stage: (title || status || '').slice(0, 24), len: raw.trim().length, content: raw });
      })()`));

      if (snap.stage && snap.stage !== lastStage) {
        lastStage = snap.stage;
        if (onStage) onStage(snap.stage);
        log('进度：' + snap.stage);
      }
      if (snap.state === 'done' || snap.state === 'aborted') sawMarker = true;

      if (snap.state === 'done') { finished = true; break; }
      if (snap.state === 'aborted') {
        throw new StepError('wait', '生成被中断（' + (snap.stage || '已停止') + '）', '可能是手动点了停止，或模型/额度异常');
      }

      const sig = [snap.state, snap.stage, snap.len, (snap.content || '').slice(-40)].join('|');
      if (sig !== lastSig) { lastSig = sig; stableSince = Date.now(); }
      const stableMs = Date.now() - stableSince;

      // 兜底：界面上完全没有完成标记时，正文稳定 12 秒且不是占位文案才算结束
      if (snap.state === 'nomarker' && stableMs >= 12000 && snap.len > 0 && !PLACEHOLDER_RE.test((snap.content || '').trim())) {
        finished = true;
        log('界面上没有「已完成」标记，按正文稳定 12 秒判定结束');
        break;
      }

      await sleep(600);
    }

    if (!finished) log('等待超时（' + (lastStage || '状态未知') + '），仍尝试取回已生成的内容');
    else if (!sawMarker) log('已按兜底规则判定结束');
    else log('专家回复完成（' + (lastStage || '已完成') + '）');

    // 8. 取回答案
    onStep('collect');
    let answer = await wb.evaluate(`(function(){
      const agents = [...document.querySelectorAll('${SEL.agent}')];
      const last = agents[agents.length - 1];
      if (!last) return '';
      const md = last.querySelector('.cr-agent__content .cr-markdown') || last.querySelector('.cr-agent__content');
      if (!md) return '';
      const clone = md.cloneNode(true);
      clone.querySelectorAll('button, .conversation-finished-footer, .cr-toolbar').forEach(e => e.remove());
      return (clone.innerText || '').trim();
    })()`);
    if (answer) answer = answer.replace(STATUS_LEAD_RE, '').trim();
    if (!answer) throw new StepError('collect', '没有取到专家的回答');

    const ms = Date.now() - t0;
    log(`完成，用时 ${(ms / 1000).toFixed(1)}s，回答 ${answer.length} 字`);
    return { ok: true, expert, prompt, answer, ms };
  } finally {
    try { wb.close(); } catch {}
  }
}
