// 注入到 WorkBuddy 渲染进程的 DOM 操作原语（对应原 lib/wb.mjs）。
// 这些代码在目标页面里执行，Rust 只负责把它送过去。

pub const HELPERS: &str = r#"
window.__wb = {
  visible(el) {
    if (!el) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) return false;
    const s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && s.opacity !== '0';
  },
  findByText(text, opts) {
    opts = opts || {};
    const exact = opts.exact !== false;
    const want = String(text).replace(/s+/g, ' ').trim();
    const tags = opts.tags || ['BUTTON','A','DIV','SPAN','LI','H1','H2','H3'];
    const candidates = [];
    for (const el of document.querySelectorAll(tags.join(','))) {
      if (!this.visible(el)) continue;
      const t = (el.innerText || el.textContent || '').replace(/s+/g, ' ').trim();
      if (!t) continue;
      const ok = exact ? t === want : t.includes(want);
      if (ok) candidates.push({ el, len: t.length, isBtn: el.tagName === 'BUTTON' || el.tagName === 'A' });
    }
    if (!candidates.length) return null;
    candidates.sort((a, b) => {
      if (a.isBtn !== b.isBtn) return a.isBtn ? -1 : 1;
      return a.len - b.len;
    });
    return candidates[0].el;
  },
  clickEl(el) {
    if (!el) return false;
    el.scrollIntoView({ block: 'center' });
    const r = el.getBoundingClientRect();
    const x = r.left + r.width / 2, y = r.top + r.height / 2;
    for (const type of ['pointerover','pointerdown','mousedown','pointerup','mouseup','click']) {
      const Ctor = type.startsWith('pointer') ? PointerEvent : MouseEvent;
      el.dispatchEvent(new Ctor(type, { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 0 }));
    }
    return true;
  },
  clickText(text, opts) {
    const el = this.findByText(text, opts);
    if (!el) return null;
    this.clickEl(el);
    return (el.innerText || el.textContent || '').trim().replace(/s+/g, ' ').slice(0, 40);
  },
  setText(el, text) {
    if (!el) return 'no-element';
    el.focus();
    if (el.isContentEditable) {
      const sel = window.getSelection();
      sel.removeAllRanges();
      const range = document.createRange();
      range.selectNodeContents(el);
      sel.addRange(range);
      document.execCommand('insertText', false, text);
      el.dispatchEvent(new InputEvent('input', { bubbles: true, data: text, inputType: 'insertText' }));
      return 'contenteditable-ok';
    }
    const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, text);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return 'value-ok';
  },
  composer() {
    const el = document.querySelector('[contenteditable="true"]');
    if (el) return el;
    return document.querySelector('textarea');
  },
  // 搜索结果里找专家卡片：排除「没有找到 / 无结果」这类提示文字，
  // 否则查询词出现在提示里会被误当成卡片（会导致点进去后没有「召唤」按钮）
  findExpert(name) {
    const want = String(name).replace(/s+/g, ' ').trim();
    if (!want) return null;
    const noise = /没有找到|无结果|暂无|搜索不到|未找到/;
    const scored = [];
    for (const el of document.querySelectorAll('button,a,div,span,li')) {
      if (!this.visible(el)) continue;
      const t = (el.innerText || '').replace(/s+/g, ' ').trim();
      if (!t || noise.test(t)) continue;
      if (t.length > want.length + 40) continue;
      const exact = t === want;
      if (!exact && !t.startsWith(want)) continue;
      scored.push({ el, exact, len: t.length });
    }
    if (!scored.length) return null;
    scored.sort((a, b) => (Number(b.exact) - Number(a.exact)) || (a.len - b.len));
    return scored[0].el;
  }
};
'ok'
"#;

pub const SEARCH_INPUT: &str = r#"input[placeholder="搜索专家"]"#;
pub const AGENT: &str = ".cr-agent";

/// 一轮回复的状态快照；返回 JSON 字符串，Rust 侧解析
pub const SNAPSHOT_JS: &str = r#"
(function(){
  const agents = [...document.querySelectorAll('.cr-agent')];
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
})()
"#;
