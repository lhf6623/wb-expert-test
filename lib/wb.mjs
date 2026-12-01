// WorkBuddy 页面操作原语（基于 CDP + Runtime.evaluate）
import { connectPage } from './cdp.mjs';

const HELPERS = String.raw`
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
    const want = String(text).replace(/\s+/g, ' ').trim();
    const tags = opts.tags || ['BUTTON','A','DIV','SPAN','LI','H1','H2','H3'];
    const candidates = [];
    for (const el of document.querySelectorAll(tags.join(','))) {
      if (!this.visible(el)) continue;
      const t = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
      if (!t) continue;
      const ok = exact ? t === want : t.includes(want);
      if (ok) candidates.push({ el, len: t.length, tag: el.tagName, isBtn: el.tagName === 'BUTTON' || el.tagName === 'A' });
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
    return (el.innerText || el.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 40);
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
  }
};
'ok'`;

export async function open(opts = {}) {
  const page = await connectPage(opts.port);
  const { evaluate, send, close } = page;
  await evaluate(HELPERS);

  const api = {
    page, evaluate, send, close,
    async text(max = 4000) { return (await evaluate('document.body.innerText')).slice(0, max); },
    async clickText(text, opts = {}) {
      return await evaluate(`window.__wb.clickText(${JSON.stringify(text)}, ${JSON.stringify(opts)})`);
    },
    async clickSelector(sel) {
      return await evaluate(`(function(){ const el = document.querySelector(${JSON.stringify(sel)}); if(!el) return null; window.__wb.clickEl(el); return true; })()`);
    },
    async setBySelector(sel, text) {
      return await evaluate(`window.__wb.setText(document.querySelector(${JSON.stringify(sel)}), ${JSON.stringify(text)})`);
    },
    async queryTexts(sel, limit = 30) {
      return JSON.parse(await evaluate(`JSON.stringify([...document.querySelectorAll(${JSON.stringify(sel)})].slice(0,${limit}).map(e => (e.innerText||e.textContent||'').trim().replace(/\\s+/g,' ').slice(0,80)))`));
    },
    async setComposer(text) {
      return await evaluate(`window.__wb.setText(window.__wb.composer(), ${JSON.stringify(text)})`);
    },
    async clickAria(label) {
      return await evaluate(`(function(){ const el = [...document.querySelectorAll('[aria-label]')].find(e => e.getAttribute('aria-label') === ${JSON.stringify(label)} && window.__wb.visible(e)); if(!el) return null; window.__wb.clickEl(el); return true; })()`);
    },
    async clickSend() {
      const a = await this.clickAria('发送');
      if (a) return 'aria';
      return await evaluate(`(function(){ const el = [...document.querySelectorAll('button')].filter(e=>window.__wb.visible(e) && !e.disabled).pop(); if(!el) return null; window.__wb.clickEl(el); return 'last-button'; })()`);
    },
    async waitFor(fnBody, timeoutMs = 15000, interval = 250) {
      const start = Date.now();
      while (Date.now() - start < timeoutMs) {
        const v = await evaluate(`(function(){ ${fnBody} })()`);
        if (v) return v;
        await new Promise(r => setTimeout(r, interval));
      }
      return null;
    },
    async dump(limit = 40) {
      return JSON.parse(await evaluate(`JSON.stringify([...document.querySelectorAll('input,textarea,[contenteditable="true"],button,a')].filter(e=>window.__wb.visible(e)).slice(0,${limit}).map(el => ({tag: el.tagName, ph: el.getAttribute('placeholder'), aria: el.getAttribute('aria-label'), txt: (el.innerText||'').trim().replace(/\\s+/g,' ').slice(0,40)})))`));
    },
  };
  return api;
}
