<script setup lang="ts">
import { computed } from 'vue'
import type { Run } from '@/api/types'
import { formatDuration, formatTime } from '@/utils/format'

const props = defineProps<{ run: Run }>()

const emit = defineEmits<{
  remove: [id: string]
  copyPrompt: [text: string]
  copyAnswer: [run: Run]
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
</script>

<template>
  <div class="run-card" :class="run.status">
    <div class="run-head">
      <div class="run-title">{{ run.expert }}</div>
      <span class="badge" :class="badge.cls">{{ badge.text }}</span>
      <span v-if="run.batchTotal" class="batch">批次 {{ run.batchIndex }}/{{ run.batchTotal }}</span>
      <span
        v-if="run.loopRound"
        class="batch loop"
        :title="'自动循环第 ' + run.loopRound + ' 轮触发' + (run.auto ? '：' + run.auto : '')"
      >
        自动 · 第 {{ run.loopRound }} 轮
      </span>
      <div class="run-meta">
        <span>{{ formatTime(run.startedAt) }}</span>
        <template v-if="duration">
          <span>·</span>
          <span>{{ duration }}</span>
        </template>
      </div>
      <button
        class="card-icon"
        type="button"
        title="删除这条记录"
        aria-label="删除这条记录"
        @click="emit('remove', run.id)"
      >
        <svg
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="1.8"
          stroke-linecap="round"
          stroke-linejoin="round"
          aria-hidden="true"
        >
          <path d="M3 6h18" />
          <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
          <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
          <path d="M10 11v6" />
          <path d="M14 11v6" />
        </svg>
      </button>
    </div>

    <div class="run-body">
      <div class="block-label">测试语句</div>
      <div class="q-text">
        <button
          class="box-icon"
          type="button"
          title="复制这条语句"
          aria-label="复制这条语句"
          @click="emit('copyPrompt', run.prompt)"
        >
          <svg
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            stroke-width="1.8"
            stroke-linecap="round"
            stroke-linejoin="round"
            aria-hidden="true"
          >
            <rect width="14" height="14" x="8" y="8" rx="2" ry="2" />
            <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
          </svg>
        </button>
        {{ run.prompt }}
      </div>

      <template v-if="run.status === 'running'">
        <div class="steps"><span class="dotpulse" />{{ runningText }}</div>
      </template>

      <template v-else-if="run.status === 'error'">
        <div class="err-box">{{ run.stepText || '失败' }}：{{ run.error || '未知错误' }}</div>
        <div v-if="run.hint" class="hint-box">💡 {{ run.hint }}</div>
      </template>

      <template v-else>
        <div class="block-label">专家回答</div>
        <div class="a-text" :class="{ empty: !run.answer }">
          <button
            v-if="run.answer"
            class="box-icon"
            type="button"
            title="复制回答"
            aria-label="复制回答"
            @click="emit('copyAnswer', run)"
          >
            <svg
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
              stroke-linejoin="round"
              aria-hidden="true"
            >
              <rect width="14" height="14" x="8" y="8" rx="2" ry="2" />
              <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
            </svg>
          </button>
          {{ run.answer || '（空）' }}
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

.batch.loop {
  color: #0f8d5d;
  border-color: #b7e7d2;
  background: #f0fbf6;
}

.run-meta {
  color: var(--text-3);
  font-size: 12px;
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 8px;
}

.card-icon {
  flex: 0 0 auto;
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--text-3);
  width: 26px;
  height: 26px;
  border-radius: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: 0.15s ease;
}

.card-icon svg {
  width: 15px;
  height: 15px;
}

.card-icon:hover {
  background: var(--err-weak);
  color: var(--err);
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
  position: relative;
  padding: 10px 40px 10px 12px;
  white-space: pre-wrap;
  word-break: break-word;
  border-radius: 10px;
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
  padding-right: 12px;
  color: var(--text-3);
}

.box-icon {
  position: absolute;
  top: 5px;
  right: 5px;
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--text-3);
  width: 26px;
  height: 26px;
  border-radius: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: 0.15s ease;
}

.box-icon svg {
  width: 15px;
  height: 15px;
}

.box-icon:hover {
  background: rgba(0, 0, 0, 0.06);
  color: var(--text);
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

  .batch.loop {
    color: #4ade80;
    border-color: #1f6b4d;
    background: #122a20;
  }

  .q-text {
    background: #1f232b;
    border-color: #2a2f38;
  }

  .a-text {
    background: #171a20;
    border-color: #2a2f38;
  }

  .box-icon:hover {
    background: rgba(255, 255, 255, 0.08);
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
