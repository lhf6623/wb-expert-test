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
  saveExpert: [expert: string]
  setLoop: [input: LoopInput]
  refresh: []
}>()

const { expert, prompt } = useDraft()

// 本地草稿还是空的时候用配置里的专家，避免覆盖用户正在输入的内容
watch(
  () => props.config.expert,
  (value) => {
    if (!expert.value) expert.value = value
  },
  { immediate: true },
)

function expertLabel(item: ExpertInfo): string {
  return item.name + (item.profession ? ' · ' + item.profession : '') + (item.version ? ' (v' + item.version + ')' : '')
}

function submit() {
  const expertName = expert.value.trim()
  const text = prompt.value.trim()
  if (!expertName) return emit('invalid', '请先填写专家名字（市场里显示的那个）')
  if (!text) return emit('invalid', '请先填写测试语句')
  emit('run', { expert: expertName, prompt: text })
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
    expert: expert.value.trim(),
    prompt: prompt.value,
  }
  if (loopInput.enabled && !loopInput.prompt.trim()) {
    return emit('invalid', '先写一条测试语句，自动循环才知道要发什么')
  }
  if (loopInput.enabled && !loopInput.expert) {
    return emit('invalid', '先填专家名字')
  }
  emit('setLoop', loopInput)
}

const hintText = computed(() =>
  props.isRunning
    ? 'WorkBuddy 正在生成回复，完成后会自动取回答案…'
    : '会在 WorkBuddy 里新开一个对话，结果同时显示在右侧（Ctrl/⌘ + Enter 快捷发送）',
)
</script>

<template>
  <div class="run-form">
    <div class="panel-head">
      <h2>发起一次测试</h2>
      <button class="icon-btn" title="刷新专家列表" @click="emit('refresh')">↻</button>
    </div>

    <label class="field">
      <span class="field-label">专家（填市场里显示的名字，可从下拉里选）</span>
      <input
        v-model="expert"
        list="expert-list"
        placeholder="例如：高考志愿专业咨询师"
        autocomplete="off"
        @change="emit('saveExpert', expert.trim())"
      />
      <datalist id="expert-list">
        <option v-for="item in experts" :key="item.key" :value="item.query || item.name" :label="expertLabel(item)" />
      </datalist>
    </label>

    <label class="field grow">
      <span class="field-label">测试语句</span>
      <textarea
        v-model="prompt"
        rows="6"
        placeholder="输入这次要发给专家的测试语句…"
        @keydown="onKeydown"
      />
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
