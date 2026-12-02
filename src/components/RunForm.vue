<script setup lang="ts">
import { computed, watch } from 'vue'
import type { AppConfig, ExpertInfo, LoopInput, LoopState, RunTestInput } from '@/api/types'
import { useDraft } from '@/composables/useDraft'
import PromptChips from './PromptChips.vue'
import AutoLoopPanel from './AutoLoopPanel.vue'

const props = defineProps<{
  experts: ExpertInfo[]
  config: AppConfig
  loop: LoopState
  isRunning: boolean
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

function expertLabel(item: ExpertInfo): string {
  return item.name + (item.profession ? ' · ' + item.profession : '') + (item.version ? ' (v' + item.version + ')' : '')
}

function addFromInput() {
  if (addExpert(expertInput.value)) emit('saveExperts', [...selected.value])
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
  if (loopInput.enabled && !loopInput.experts.length) {
    return emit('invalid', '先添加至少一个专家')
  }
  if (loopInput.enabled && !loopInput.prompt.trim()) {
    return emit('invalid', '先写一条测试语句，自动循环才知道要发什么')
  }
  emit('setLoop', loopInput)
}

const hintText = computed(() => {
  if (props.isRunning) return 'WorkBuddy 正在生成回复，完成后会自动取回答案…'
  const count = selected.value.length
  if (count > 1) return '会依次测试 ' + count + ' 个专家（上一个跑完再跑下一个），结果分别成记录'
  return '会在 WorkBuddy 里新开一个对话，结果同时显示在右侧（Ctrl/⌘ + Enter 快捷发送）'
})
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
        <input
          v-model="expertInput"
          list="expert-list"
          placeholder="输入专家名后回车添加"
          autocomplete="off"
          @keydown.enter.prevent="addFromInput"
        />
        <button class="btn small" type="button" @click="addFromInput">添加</button>
      </div>
      <datalist id="expert-list">
        <option v-for="item in experts" :key="item.key" :value="item.query || item.name" :label="expertLabel(item)" />
      </datalist>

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
        <button class="btn primary run" :class="{ loading: isRunning }" :disabled="isRunning" @click="submit">
          {{ isRunning ? '测试运行中…' : '开始测试' }}
          <span v-if="isRunning" class="spinner" />
        </button>
        <button v-if="isRunning" class="btn ghost" title="中断这次测试，重置运行状态" @click="emit('cancel')">
          取消
        </button>
      </div>
      <span class="hint">{{ hintText }}</span>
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
  overflow: hidden;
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

.expert-add input {
  flex: 1 1 auto;
  min-width: 0;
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
</style>
