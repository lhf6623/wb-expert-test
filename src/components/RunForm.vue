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
}>()

const emit = defineEmits<{
  run: [input: RunTestInput]
  cancel: []
  invalid: [message: string]
  savePrompts: [prompts: string[], reason: 'saved' | 'removed' | 'cleared']
  saveExperts: [experts: string[]]
  setLoop: [input: LoopInput]
  refresh: []
}>()

const { experts: selected, expertInput, prompt, addExpert, removeExpert, setExperts } = useDraft()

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

function removeSelected(name: string) {
  removeExpert(name)
  emit('saveExperts', [...selected.value])
}

function submit() {
  const list = [...selected.value]
  const text = prompt.value.trim()
  if (!list.length) return emit('invalid', '请先添加至少一个专家')
  if (!text) return emit('invalid', '请先填写测试语句')
  emit('run', { experts: list, prompt: text })
}

function onKeydown(event: KeyboardEvent) {
  if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
    event.preventDefault()
    submit()
  }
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
</script>

<template>
  <div class="run-form">
    <div class="panel-head">
      <h2>发起一次测试</h2>
      <button class="icon-btn" title="刷新专家列表" @click="emit('refresh')">↻</button>
    </div>

    <div class="field">
      <span class="field-label">专家（可添加多个，按顺序逐个测试）</span>
      <div class="expert-add">
        <div ref="expertField" class="expert-input-wrap" @focusout="onExpertFocusOut">
          <input
            v-model="expertInput"
            type="text"
            placeholder="输入专家名后回车添加"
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
        <button class="btn small" type="button" @click="addFromInput">添加</button>
      </div>

      <div v-if="selected.length" class="expert-chips">
        <span v-for="(name, index) in selected" :key="name" class="expert-chip">
          <span class="order">{{ index + 1 }}</span>
          <span class="name" :title="name">{{ name }}</span>
          <button class="expert-del" type="button" title="移除这个专家" @click="removeSelected(name)">×</button>
        </span>
      </div>
      <span v-else class="muted">还没有专家，至少添加一个</span>
    </div>

    <label class="field grow">
      <span class="field-label">测试语句</span>
      <textarea v-model="prompt" rows="6" placeholder="输入这次要发给专家的测试语句…" @keydown="onKeydown" />
    </label>

    <PromptChips
      :prompts="config.prompts"
      @select="selectPrompt"
      @remove="removePrompt"
      @clear="clearPrompts"
      @save="saveCurrentPrompt"
    />

    <div class="run-row">
      <div class="run-buttons">
        <button
          class="btn primary run"
          :class="{ loading: isRunning }"
          :title="
            isRunning
              ? 'WorkBuddy 正在生成回复，完成后自动取回答案'
              : 'Ctrl/⌘ + Enter 也可以发送；有多个专家时按顺序逐个测试'
          "
          :disabled="isRunning || !ready"
          @click="submit"
        >
          {{ isRunning ? '测试运行中…' : '开始测试' }}
          <span v-if="isRunning" class="spinner" />
        </button>
        <button v-if="isRunning" class="btn ghost" title="中断这次测试，重置运行状态" @click="emit('cancel')">
          取消
        </button>
      </div>
      <span v-if="hintText" class="hint">{{ hintText }}</span>
    </div>

    <AutoLoopPanel :loop="loop" @toggle="onLoopToggle" />
  </div>
</template>

<style scoped>
.run-form {
  display: flex;
  flex-direction: column;
  gap: 14px;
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
}

.field.grow {
  flex: 1 1 auto;
  min-height: 0;
}

.field.grow textarea {
  flex: 1 1 auto;
  min-height: 140px;
}

.field-label {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
  letter-spacing: 0.3px;
}

.expert-add {
  display: flex;
  gap: 8px;
  align-items: stretch;
}

.expert-input-wrap {
  position: relative;
  flex: 1 1 auto;
  min-width: 0;
}

.expert-input-wrap input {
  width: 100%;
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

.expert-chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  max-height: 96px;
  overflow-y: auto;
}

.expert-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  padding: 4px 6px 4px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: var(--brand-weak);
  color: var(--text);
  font-size: 12px;
}

.expert-chip .order {
  display: inline-grid;
  place-items: center;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: var(--brand);
  color: #fff;
  font-size: 10px;
  font-weight: 700;
  flex: 0 0 auto;
}

.expert-chip .name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.expert-del {
  appearance: none;
  border: 0;
  background: none;
  color: var(--text-3);
  font-size: 14px;
  line-height: 1;
  cursor: pointer;
  padding: 0 2px;
}

.expert-del:hover {
  color: var(--err);
}

.run-row {
  display: flex;
  flex-direction: column;
  gap: 8px;
  flex: 0 0 auto;
}

.run-buttons {
  display: flex;
  gap: 8px;
  align-items: stretch;
}

.run-buttons .btn.run {
  flex: 1 1 auto;
}

.btn.run {
  width: 100%;
  padding: 12px 16px;
  font-size: 14px;
  position: relative;
}

.btn.run.loading {
  background: #4b6ef0;
}

.spinner {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  display: inline-block;
  margin-left: 8px;
  border: 2px solid rgba(255, 255, 255, 0.35);
  border-top-color: #fff;
  animation: spin 0.8s linear infinite;
  vertical-align: -2px;
}

.hint {
  font-size: 12px;
  color: var(--text-3);
}

@media (prefers-color-scheme: dark) {
  .expert-menu {
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
  }
}
</style>
