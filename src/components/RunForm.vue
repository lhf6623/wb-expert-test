<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, watch } from 'vue'
import type { AppConfig, ExpertInfo, LoopInput, LoopState, RunTestInput } from '@/api/types'
import { useDraft } from '@/composables/useDraft'
import PromptChips from './PromptChips.vue'
import AutoLoopPanel from './AutoLoopPanel.vue'

const props = defineProps<{
  experts: ExpertInfo[]
  config: AppConfig
  loop: LoopState
  isRunning: boolean
  /** 端口测试通过才允许开始 */
  ready: boolean
  /** 正在从 WorkBuddy 读模型清单 */
  readingModels: boolean
}>()

const emit = defineEmits<{
  run: [input: RunTestInput]
  cancel: []
  invalid: [message: string]
  savePrompts: [prompts: string[], reason: 'saved' | 'removed' | 'cleared']
  saveExperts: [experts: string[]]
  saveModel: [model: string]
  readModels: []
  setLoop: [input: LoopInput]
}>()

const { experts: selected, expertInput, prompt, addExpert, removeExpert, setExperts } = useDraft()

/** 选中的模型：空 = 不切换，沿用 WorkBuddy 当前的模型 */
const model = shallowRef(props.config.model || '')
/** 用户在本界面动过下拉之后，就以界面为准，不再用轮询回来的配置回灌 */
const modelTouched = shallowRef(false)

watch(
  () => props.config.model,
  (value) => {
    // 首屏配置是异步到的：没动过下拉时用它初始化；动过之后就不让轮询覆盖
    if (modelTouched.value) return
    model.value = value || ''
  },
)

const modelOptions = computed(() => props.config.models ?? [])

function modelLabel(item: { name: string; credits: string; badge: string }): string {
  const meta = [item.credits, item.badge].filter(Boolean).join(' · ')
  return meta ? item.name + '（' + meta + '）' : item.name
}

function onModelChange() {
  modelTouched.value = true
  emit('saveModel', model.value)
  // 自动循环也在跑的时候，让循环这一轮就用新模型
  if (props.loop.enabled) {
    emit('setLoop', {
      enabled: true,
      intervalMin: props.loop.intervalMin,
      experts: [...selected.value],
      prompt: prompt.value,
      model: model.value,
    })
  }
}

const configExperts = computed(() => {
  const list = props.config.experts?.length ? props.config.experts : props.config.expert ? [props.config.expert] : []
  return list.filter((name) => name && name.trim())
})

// 本地还没有选择时，用配置里的专家初始化
watch(
  configExperts,
  (names) => {
    if (!selected.value.length && names.length) setExperts(names)
  },
  { immediate: true },
)

const expertField = shallowRef<HTMLElement | null>(null)
const expertInputEl = shallowRef<HTMLInputElement | null>(null)
const expertMenu = shallowRef<HTMLElement | null>(null)
const menuOpen = shallowRef(false)
const activeIndex = shallowRef(-1)

// 专家建议列表：本地过滤，不依赖原生 datalist——原生下拉会被 4s 轮询的重新渲染打断
const suggestions = computed(() => {
  const query = expertInput.value.trim().toLowerCase()
  const all = props.experts
  if (!query) return all.slice(0, 60)
  return all
    .filter((item) => [item.name, item.query, item.profession, item.en].join(' ').toLowerCase().includes(query))
    .slice(0, 60)
})

function openMenu() {
  menuOpen.value = true
}

// 点专家框的空白处等同于点输入框，不用精确点中那一小段
function focusExpertInput() {
  expertInputEl.value?.focus()
}

function closeMenu() {
  menuOpen.value = false
  activeIndex.value = -1
}

function chooseExpert(item: ExpertInfo) {
  if (addExpert(item.query || item.name)) emit('saveExperts', [...selected.value])
  closeMenu()
}

function onExpertFocus() {
  openMenu()
}

function onExpertInput() {
  openMenu()
  activeIndex.value = -1
}

function onExpertKeydown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    if (!menuOpen.value) return openMenu()
    if (suggestions.value.length) activeIndex.value = (activeIndex.value + 1) % suggestions.value.length
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    if (!menuOpen.value) return openMenu()
    if (suggestions.value.length) {
      activeIndex.value = activeIndex.value <= 0 ? suggestions.value.length - 1 : activeIndex.value - 1
    }
  } else if (event.key === 'Enter') {
    event.preventDefault()
    const picked = suggestions.value[activeIndex.value]
    if (menuOpen.value && picked) chooseExpert(picked)
    else addFromInput()
  } else if (event.key === 'Escape' && menuOpen.value) {
    event.preventDefault()
    closeMenu()
  }
}

function onExpertFocusOut(event: FocusEvent) {
  const next = event.relatedTarget as Node | null
  if (next && expertField.value?.contains(next)) return
  closeMenu()
}

function onDocumentPointerDown(event: PointerEvent) {
  if (!menuOpen.value) return
  const target = event.target as Node | null
  if (target && expertField.value?.contains(target)) return
  closeMenu()
}

watch(activeIndex, async (index) => {
  if (index < 0) return
  await nextTick()
  expertMenu.value?.querySelector<HTMLElement>('[data-active="true"]')?.scrollIntoView({ block: 'nearest' })
})

onMounted(() => document.addEventListener('pointerdown', onDocumentPointerDown, true))
onBeforeUnmount(() => document.removeEventListener('pointerdown', onDocumentPointerDown, true))

function addFromInput() {
  if (addExpert(expertInput.value)) emit('saveExperts', [...selected.value])
  closeMenu()
}

// 输入框里只剩空格时不显示「+」，避免一个永远点不动的按钮占位
const canAdd = computed(() => expertInput.value.trim().length > 0)

function removeSelected(name: string) {
  removeExpert(name)
  emit('saveExperts', [...selected.value])
}

function submit() {
  const list = [...selected.value]
  const text = prompt.value.trim()
  if (!list.length) return emit('invalid', '请先添加至少一个专家')
  if (!text) return emit('invalid', '请先填写测试语句')
  emit('run', { experts: list, prompt: text, model: model.value })
}

function saveCurrentPrompt() {
  const text = prompt.value.trim()
  if (!text) return emit('invalid', '先写一条测试语句')
  const next = [text, ...props.config.prompts.filter((item) => item !== text)].slice(0, 12)
  emit('savePrompts', next, 'saved')
}

function selectPrompt(text: string) {
  prompt.value = text
}

function removePrompt(text: string) {
  emit('savePrompts', props.config.prompts.filter((item) => item !== text), 'removed')
}

function clearPrompts() {
  if (!props.config.prompts.length) return
  if (!confirm('清空全部 ' + props.config.prompts.length + ' 条常用语句？')) return
  emit('savePrompts', [], 'cleared')
}

function onLoopToggle(payload: { enabled: boolean; intervalMin: number }) {
  const loopInput: LoopInput = {
    enabled: payload.enabled,
    intervalMin: payload.intervalMin,
    experts: [...selected.value],
    prompt: prompt.value,
    model: model.value,
  }
  if (loopInput.enabled && !props.ready) {
    return emit('invalid', '先在上方测试端口，连通之后才能开自动循环')
  }
  if (loopInput.enabled && !loopInput.experts.length) {
    return emit('invalid', '先添加至少一个专家')
  }
  if (loopInput.enabled && !loopInput.prompt.trim()) {
    return emit('invalid', '先写一条测试语句，自动循环才知道要发什么')
  }
  emit('setLoop', loopInput)
}

// 只有「不能点」时才需要一句提示；运行进度右栏已经在显示，这里不再重复
const hintText = computed(() =>
  props.ready ? '' : '先在上方测试端口，连通之后才能开始测试',
)

const modelHint = computed(() => {
  if (props.readingModels) return '读取中…'
  if (props.isRunning) return '正在跑测试，等这轮结束再读'
  return '从 WorkBuddy 读取模型列表'
})
</script>

<template>
  <div class="run-form">
    <div class="panel-head">
      <h2>发起测试</h2>
    </div>

    <div class="field">
      <label class="field-label" for="expert-input">专家</label>
      <div ref="expertField" class="expert-box" @click.self="focusExpertInput" @focusout="onExpertFocusOut">
        <span v-for="(name, index) in selected" :key="name" class="expert-chip">
          <span class="order" aria-hidden="true">{{ index + 1 }}</span>
          <span class="name" :title="name">{{ name }}</span>
          <button
            class="expert-del"
            type="button"
            :title="'移除 ' + name"
            :aria-label="'移除 ' + name"
            @click="removeSelected(name)"
          >
            ×
          </button>
        </span>

        <input
          id="expert-input"
          ref="expertInputEl"
          v-model="expertInput"
          class="expert-input"
          type="text"
          placeholder="输入专家名，回车添加"
          autocomplete="off"
          role="combobox"
          aria-controls="expert-suggestions"
          aria-autocomplete="list"
          :aria-expanded="menuOpen"
          :aria-activedescendant="activeIndex >= 0 ? 'expert-opt-' + activeIndex : undefined"
          @focus="onExpertFocus"
          @click="openMenu"
          @input="onExpertInput"
          @keydown="onExpertKeydown"
        />

        <button
          v-if="canAdd"
          class="expert-add"
          type="button"
          title="添加这位专家"
          aria-label="添加这位专家"
          @click="addFromInput"
        >
          +
        </button>

        <div v-if="menuOpen" id="expert-suggestions" ref="expertMenu" class="expert-menu" role="listbox">
          <template v-if="suggestions.length">
            <button
              v-for="(item, index) in suggestions"
              :id="'expert-opt-' + index"
              :key="item.key"
              type="button"
              class="expert-option"
              :class="{ active: index === activeIndex }"
              :data-active="index === activeIndex ? 'true' : undefined"
              role="option"
              :aria-selected="index === activeIndex"
              @mousedown.prevent
              @mouseenter="activeIndex = index"
              @click="chooseExpert(item)"
            >
              <span class="opt-name">{{ item.name }}</span>
              <span class="opt-meta">
                <span v-if="item.profession">{{ item.profession }}</span>
                <span v-if="item.version">v{{ item.version }}</span>
              </span>
            </button>
          </template>
          <div v-else class="expert-menu-empty">没有匹配的专家</div>
        </div>
      </div>
    </div>

    <div class="field">
      <div class="label-row">
        <label class="field-label" for="model-select">模型</label>
        <span class="label-meta">{{ modelOptions.length ? modelOptions.length + ' 个可选' : '未读取' }}</span>
      </div>
      <div class="model-row">
        <select id="model-select" v-model="model" class="model-select" @change="onModelChange">
          <option value="">不切换（沿用 WorkBuddy 当前模型）</option>
          <option v-for="item in modelOptions" :key="item.name" :value="item.name">
            {{ modelLabel(item) }}
          </option>
        </select>
        <button
          class="model-refresh"
          type="button"
          :disabled="readingModels || isRunning"
          :title="modelHint"
          aria-label="从 WorkBuddy 读取模型列表"
          @click="emit('readModels')"
        >
          <span class="refresh-glyph" :class="{ spinning: readingModels }" aria-hidden="true">↻</span>
        </button>
      </div>
    </div>

    <div class="field grow">
      <div class="label-row">
        <label class="field-label" for="prompt-input">测试语句</label>
        <button
          class="link-btn"
          type="button"
          :disabled="!prompt.trim()"
          title="把这句存进下面的常用语句"
          @click="saveCurrentPrompt"
        >
          存为常用
        </button>
      </div>
      <textarea
        id="prompt-input"
        v-model="prompt"
        rows="5"
        placeholder="输入这次要发给专家的话…"
      />
    </div>

    <PromptChips
      v-if="config.prompts.length"
      :prompts="config.prompts"
      @select="selectPrompt"
      @remove="removePrompt"
      @clear="clearPrompts"
    />

    <div class="run-footer">
      <div class="run-row">
        <button
          class="btn primary run"
          :class="{ loading: isRunning }"
          :title="
            isRunning
              ? 'WorkBuddy 正在生成回复，完成后自动取回答案'
              : '有多个专家时按顺序逐个测试'
          "
          :disabled="isRunning || !ready"
          @click="submit"
        >
          <span>{{ isRunning ? '测试运行中…' : '开始测试' }}</span>
          <span v-if="isRunning" class="spinner" aria-hidden="true" />
        </button>
        <button v-if="isRunning" class="btn ghost cancel" title="中断这次测试，重置运行状态" @click="emit('cancel')">
          取消
        </button>
      </div>
      <p v-if="hintText" class="hint">{{ hintText }}</p>

      <div class="auto-slot">
        <AutoLoopPanel :loop="loop" @toggle="onLoopToggle" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.run-form {
  display: flex;
  flex-direction: column;
  gap: 16px;
  flex: 1 1 auto;
  min-height: 0;
  /* 窗口压得很矮时宁可整列滚动，也不要把底部按钮/循环开关挤掉 */
  overflow-y: auto;
  overflow-x: hidden;
  padding-right: 2px;
  scrollbar-width: thin;
  scrollbar-color: var(--line-strong) transparent;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 7px;
  flex: 0 0 auto;
  min-width: 0;
}

.field.grow {
  flex: 1 1 auto;
  min-height: 0;
}

.field.grow textarea {
  flex: 1 1 auto;
  min-height: 120px;
}

.field-label {
  font-size: 12px;
  font-weight: 650;
  color: var(--text-2);
  letter-spacing: 0.3px;
}

.label-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 10px;
  min-width: 0;
}

.label-meta {
  font-size: 11.5px;
  color: var(--text-3);
  white-space: nowrap;
}

/* ---------- 专家：标签 + 输入合成一个控件 ---------- */
.expert-box {
  position: relative;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  min-height: 40px;
  padding: 5px 6px 5px 8px;
  border: 1px solid var(--line-strong);
  border-radius: 10px;
  background: #fff;
  transition: 0.15s ease;
  cursor: text;
}

.expert-box:focus-within {
  border-color: var(--brand);
  box-shadow: 0 0 0 3px rgba(47, 92, 246, 0.13);
}

.expert-input {
  flex: 1 1 120px;
  width: auto;
  min-width: 100px;
  height: 28px;
  padding: 2px 2px;
  border: 0;
  border-radius: 0;
  background: transparent;
  font-size: 13px;
}

.expert-input:focus {
  border-color: transparent;
  box-shadow: none;
}

.expert-add {
  flex: 0 0 auto;
  width: 26px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: 7px;
  background: var(--brand-weak);
  color: var(--brand);
  font-size: 16px;
  line-height: 1;
  cursor: pointer;
}

.expert-add:hover {
  background: #dfe6ff;
}

.expert-chip {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  max-width: 100%;
  padding: 3px 3px 3px 6px;
  border-radius: 7px;
  background: var(--brand-weak);
  color: var(--text);
  font-size: 12px;
}

.expert-chip .order {
  display: inline-grid;
  place-items: center;
  width: 15px;
  height: 15px;
  border-radius: 50%;
  background: var(--brand);
  color: #fff;
  font-size: 9.5px;
  font-weight: 700;
  flex: 0 0 auto;
}

.expert-chip .name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.expert-del {
  appearance: none;
  display: grid;
  place-items: center;
  width: 18px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 5px;
  background: none;
  color: var(--text-3);
  font-size: 14px;
  line-height: 1;
  cursor: pointer;
}

.expert-del:hover {
  color: var(--err);
}

.expert-menu {
  position: absolute;
  z-index: 30;
  top: calc(100% + 6px);
  left: 0;
  right: 0;
  max-height: 280px;
  overflow-y: auto;
  padding: 4px;
  background: var(--panel);
  border: 1px solid var(--line-strong);
  border-radius: 10px;
  box-shadow: 0 10px 30px rgba(16, 24, 40, 0.14);
  scrollbar-width: thin;
  scrollbar-color: var(--line-strong) transparent;
}

.expert-option {
  appearance: none;
  display: flex;
  align-items: baseline;
  gap: 8px;
  width: 100%;
  border: 0;
  background: none;
  color: var(--text);
  padding: 7px 9px;
  border-radius: 8px;
  cursor: pointer;
  text-align: left;
  font: inherit;
  font-size: 12.5px;
}

.expert-option.active,
.expert-option:hover {
  background: var(--brand-weak);
}

.expert-option .opt-name {
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.expert-option .opt-meta {
  margin-left: auto;
  display: flex;
  gap: 6px;
  color: var(--text-3);
  font-size: 11px;
  white-space: nowrap;
}

.expert-menu-empty {
  padding: 8px 9px;
  font-size: 12px;
  color: var(--text-3);
}

/* ---------- 模型 ---------- */
.model-row {
  display: flex;
  gap: 8px;
  align-items: stretch;
}

.model-select {
  flex: 1 1 auto;
  min-width: 0;
  height: 40px;
  padding: 0 11px;
}

.model-refresh {
  flex: 0 0 auto;
  width: 40px;
  height: 40px;
  padding: 0;
  display: grid;
  place-items: center;
  border: 1px solid var(--line-strong);
  border-radius: 10px;
  background: #fff;
  color: var(--text-2);
  cursor: pointer;
  transition: 0.15s ease;
}

.model-refresh:hover:not(:disabled) {
  border-color: var(--brand);
  color: var(--brand);
  background: var(--brand-weak);
}

.model-refresh:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.refresh-glyph {
  font-size: 16px;
  line-height: 1;
}

.refresh-glyph.spinning {
  animation: spin 0.9s linear infinite;
}

/* ---------- 底部操作区 ---------- */
.run-footer {
  flex: 0 0 auto;
  position: sticky;
  bottom: 0;
  z-index: 5;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-top: 14px;
  /* 底部留一口气：开关的放大的点击热区会溢出 8px，不留就会顶出一条滚动条 */
  padding-bottom: 8px;
  background: var(--panel);
  border-top: 1px solid var(--line);
}

.run-row {
  display: flex;
  gap: 8px;
  align-items: stretch;
}

.run-row .btn.run {
  flex: 1 1 auto;
}

.btn.run {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  width: 100%;
  padding: 11px 16px;
  font-size: 14px;
  position: relative;
}

.btn.run.loading {
  background: #4b6ef0;
}

.cancel {
  flex: 0 0 auto;
  padding: 11px 14px;
  font-size: 13px;
}

.hint {
  margin: 0;
  font-size: 12px;
  color: var(--warn);
}

.auto-slot {
  padding-top: 2px;
}

.spinner {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  display: inline-block;
  border: 2px solid rgba(255, 255, 255, 0.35);
  border-top-color: #fff;
  animation: spin 0.8s linear infinite;
}

.link-btn:disabled {
  color: var(--text-3);
  cursor: default;
  text-decoration: none;
}

@media (prefers-color-scheme: dark) {
  .expert-box,
  .model-refresh {
    background: #191c22;
  }

  .expert-add {
    background: var(--brand-weak);
    color: var(--brand);
  }

  .expert-add:hover {
    background: #24305c;
  }

  .expert-menu {
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
  }
}
</style>
