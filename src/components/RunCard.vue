<script setup lang="ts">
import { computed } from 'vue'
import type { Run } from '@/api/types'
import { formatDuration, formatTime } from '@/utils/format'

const props = defineProps<{ run: Run }>()

const emit = defineEmits<{
  remove: [id: string]
  reuse: [prompt: string]
  copy: [run: Run]
  reveal: []
}>()

const badge = computed(() => {
  if (props.run.status === 'running') return { text: '运行中', cls: 'running' }
  if (props.run.status === 'done') return { text: '完成', cls: 'done' }
  return { text: '失败', cls: 'error' }
})

const duration = computed(() => {
  if (props.run.ms) return formatDuration(props.run.ms)
  if (props.run.status === 'running' && props.run.startedAt) {
    return '已 ' + Math.round((Date.now() - props.run.startedAt) / 1000) + 's'
  }
  return ''
})

const runningText = computed(() => {
  const base = props.run.stepText || '运行中…'
  return props.run.stage ? base + ' · ' + props.run.stage : base
})

const shotUrl = computed(() =>
  props.run.shot ? props.run.shot + '?t=' + (props.run.finishedAt || Date.now()) : '',
)
</script>

<template>
  <div class="run-card" :class="run.status">
    <div class="run-head">
      <div class="run-title">{{ run.expert }}</div>
      <span class="badge" :class="badge.cls">{{ badge.text }}</span>
      <span v-if="run.batchTotal" class="batch">批次 {{ run.batchIndex }}/{{ run.batchTotal }}</span>
      <div class="run-meta">
        <span>{{ formatTime(run.startedAt) }}</span>
        <template v-if="duration">
          <span>·</span>
          <span>{{ duration }}</span>
        </template>
      </div>
    </div>

    <div class="run-body">
      <div class="block-label">测试语句</div>
      <div class="q-text">{{ run.prompt }}</div>

      <template v-if="run.status === 'running'">
        <div class="steps"><span class="dotpulse" />{{ runningText }}</div>
      </template>

      <template v-else-if="run.status === 'error'">
        <div class="err-box">{{ run.stepText || '失败' }}：{{ run.error || '未知错误' }}</div>
        <div v-if="run.hint" class="hint-box">💡 {{ run.hint }}</div>
        <div class="run-actions">
          <button class="btn small" @click="emit('reuse', run.prompt)">复用这条语句</button>
          <button class="btn small ghost" @click="emit('remove', run.id)">删除</button>
        </div>
      </template>

      <template v-else>
        <div class="block-label">专家回答</div>
        <div class="a-text" :class="{ empty: !run.answer }">{{ run.answer || '（空）' }}</div>
        <div class="run-actions">
          <button class="btn small" @click="emit('copy', run)">复制回答</button>
          <button class="btn small" @click="emit('reveal')">在 WorkBuddy 中查看</button>
          <button class="btn small" @click="emit('reuse', run.prompt)">复用这条语句</button>
          <a v-if="shotUrl" class="btn small" :href="shotUrl" target="_blank" rel="noreferrer">看界面截图</a>
          <button class="btn small ghost" @click="emit('remove', run.id)">删除</button>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.run-card {
  border: 1px solid var(--line);
  border-radius: 12px;
  background: #fff;
  overflow: hidden;
}

.run-card.running {
  border-color: #c8d2ff;
  box-shadow: 0 0 0 3px rgba(47, 92, 246, 0.08);
}

.run-card.error {
  border-color: #f3c9c5;
}

.run-head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 14px;
  background: #fbfcfd;
  border-bottom: 1px solid var(--line);
}

.run-title {
  font-weight: 600;
  font-size: 13px;
}

.batch {
  font-size: 11px;
  color: var(--text-3);
  border: 1px solid var(--line);
  border-radius: 999px;
  padding: 1px 7px;
  white-space: nowrap;
}

.run-meta {
  color: var(--text-3);
  font-size: 12px;
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 8px;
}

.run-body {
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.block-label {
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.6px;
  color: var(--text-3);
  text-transform: uppercase;
}

.q-text,
.a-text {
  white-space: pre-wrap;
  word-break: break-word;
  border-radius: 10px;
  padding: 10px 12px;
  font-size: 13px;
  line-height: 1.7;
}

.q-text {
  background: #f7f8fa;
  color: var(--text-2);
  border: 1px solid var(--line);
}

.a-text {
  background: #fff;
  border: 1px solid var(--line);
}

.a-text.empty {
  color: var(--text-3);
}

.steps {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  color: var(--brand);
}

.steps .dotpulse {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--brand);
  animation: pulse 1.1s ease-in-out infinite;
}

.err-box {
  background: var(--err-weak);
  color: var(--err);
  border: 1px solid #f3c9c5;
  border-radius: 10px;
  padding: 9px 11px;
  font-size: 12.5px;
}

.hint-box {
  background: var(--warn-weak);
  color: var(--warn);
  border: 1px solid #ffe0b8;
  border-radius: 10px;
  padding: 9px 11px;
  font-size: 12.5px;
}

.run-actions {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
}

@media (prefers-color-scheme: dark) {
  .run-card {
    background: #1b1e24;
    border-color: #2a2f38;
  }

  .run-card.running {
    border-color: #3c4f96;
    box-shadow: 0 0 0 3px rgba(90, 120, 255, 0.12);
  }

  .run-card.error {
    border-color: #5c2b2b;
  }

  .run-head {
    background: #1f232b;
    border-color: #2a2f38;
  }

  .q-text {
    background: #1f232b;
    border-color: #2a2f38;
  }

  .a-text {
    background: #171a20;
    border-color: #2a2f38;
  }

  .err-box {
    background: var(--err-weak);
    border-color: #5c2b2b;
    color: #ffb3ac;
  }

  .hint-box {
    background: var(--warn-weak);
    border-color: #5a4517;
    color: #fbd38d;
  }
}
</style>
