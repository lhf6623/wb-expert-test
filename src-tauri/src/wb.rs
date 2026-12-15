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
    const want = String(text).replace(/\s+/g, ' ').trim();
    const tags = opts.tags || ['BUTTON','A','DIV','SPAN','LI','H1','H2','H3'];
    const candidates = [];
    for (const el of document.querySelectorAll(tags.join(','))) {
      if (!this.visible(el)) continue;
      const t = (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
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
  },
  // ---------- 模型选择器 ----------
  // 输入框工具栏右侧的「当前模型」按钮；有多个时取离输入框最近的那个。
  modelTrigger() {
    const list = [...document.querySelectorAll('.cr-model-selector__trigger')].filter(el => this.visible(el));
    if (!list.length) return null;
    if (list.length === 1) return list[0];
    const composer = this.composer();
    if (!composer) return list[0];
    const base = composer.getBoundingClientRect();
    const distance = el => {
      const r = el.getBoundingClientRect();
      return Math.abs(r.top - base.top) + Math.abs(r.left - base.left);
    };
    return list.slice().sort((a, b) => distance(a) - distance(b))[0];
  },
  modelLabel() {
    const trigger = this.modelTrigger();
    if (!trigger) return '';
    const label = trigger.querySelector('.cr-model-selector__trigger-label');
    return ((label ? label.innerText : trigger.innerText) || '').replace(/\s+/g, ' ').trim();
  },
  modelPopover() {
    const list = [...document.querySelectorAll('.cr-model-selector__popover')].filter(el => this.visible(el));
    return list.length ? list[list.length - 1] : null;
  },
  modelItems() {
    const pop = this.modelPopover();
    if (!pop) return [];
    return [...pop.querySelectorAll('.cr-model-selector__item')].map(el => {
      const pick = sel => {
        const node = el.querySelector(sel);
        return node ? (node.innerText || '').replace(/\s+/g, ' ').trim() : '';
      };
      return {
        el,
        name: pick('.cr-model-selector__item-name'),
        credits: pick('.cr-model-selector__item-credits'),
        badge: pick('.cr-model-selector__item-badge'),
        selected: el.classList.contains('cr-model-selector__item--selected'),
      };
    });
  },
  openModelMenu() {
    const trigger = this.modelTrigger();
    if (!trigger) return 'no-trigger';
    if (this.modelPopover()) return 'already-open';
    this.clickEl(trigger);
    return 'clicked';
  },
  closeModelMenu() {
    if (!this.modelPopover()) return 'already-closed';
    const trigger = this.modelTrigger();
    if (!trigger) return 'no-trigger';
    this.clickEl(trigger);
    return 'clicked';
  },
  // 按名字精确点一个模型（忽略大小写和空白差异），返回真正点中的名字；没点到返回 ''
  pickModel(name) {
    const normalize = s => String(s).replace(/\s+/g, ' ').trim().toLowerCase();
    const want = normalize(name);
    if (!want) return '';
    const items = this.modelItems();
    const hit = items.find(item => normalize(item.name) === want);
    if (!hit) return '';
    this.clickEl(hit.el);
    return hit.name;
  },
  // 搜索结果里找专家卡片：排除「没有找到 / 无结果」这类提示文字，
  // 否则查询词出现在提示里会被误当成卡片（会导致点进去后没有「召唤」按钮）
  // 只看专家卡片的标题，且必须全等。搜索结果会把命中的关键字拆成
  // span.market-search-highlight：比如「错题喵|高中全科辅导」里的高亮段
  // 恰好等于查询词，扫全页文字会先点到它、误开别的专家。
  // 卡片是 article[role=button]，标题是卡片里 class 含 _role_ 的节点。
  expertTitle(card) {
    if (!card) return null;
    for (const el of card.querySelectorAll('[class*="_role_"]')) {
      if (this.visible(el)) return el;
    }
    return null;
  },
  findExpert(name) {
    const want = String(name).replace(/\s+/g, ' ').trim();
    if (!want) return null;
    const noise = /没有找到|无结果|暂无|搜索不到|未找到/;
    const match = title => {
      if (!title) return null;
      const t = (title.innerText || '').replace(/\s+/g, ' ').trim();
      if (!t || noise.test(t) || t !== want) return null;
      return title;
    };
    for (const card of document.querySelectorAll('article[role="button"]')) {
      if (!this.visible(card)) continue;
      const hit = match(this.expertTitle(card));
      if (hit) return hit;
    }
    // 兜底：卡片结构变了时仍只认标题节点，不回到全页扫字（否则又会点到高亮子串）
    for (const el of document.querySelectorAll('[class*="_role_"]')) {
      if (!this.visible(el)) continue;
      const hit = match(el);
      if (hit) return hit;
    }
    return null;
  }
};
'ok'
"#;

pub const SEARCH_INPUT: &str = r#"input[placeholder="搜索专家"]"#;
pub const AGENT: &str = ".cr-agent";

/// 模型下拉里的候选项（在页面里展开菜单后取）；返回 JSON 数组字符串
pub const LIST_MODELS_JS: &str = "JSON.stringify(window.__wb.modelItems().map(item => ({ name: item.name, credits: item.credits, badge: item.badge, selected: item.selected })))";

/// 页面上模型下拉的一项（`LIST_MODELS_JS` 的解析目标）
#[derive(serde::Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ModelItem {
    pub name: String,
    #[serde(default)]
    pub credits: String,
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub selected: bool,
}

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
