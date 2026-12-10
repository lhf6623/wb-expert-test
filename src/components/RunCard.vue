<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, watch } from 'vue'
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

const showBatch = computed(() => (props.run.batchTotal ?? 0) > 1)
const showLoop = computed(() => Boolean(props.run.loopRound))

/** 长回答先折起：展开按钮只在真的溢出时出现（量一下 clamped 元素的 scrollHeight） */
const expanded = shallowRef(false)
const hasOverflow = shallowRef(false)
const answerEl = shallowRef<HTMLElement | null>(null)
const answerId = computed(() => 'answer-' + props.run.id)

function measureOverflow() {
  const el = answerEl.value
  if (!el || expanded.value) return
  const next = el.scrollHeight > el.clientHeight + 2
  if (next !== hasOverflow.value) hasOverflow.value = next
}

async function onResize() {
  await nextTick()
  measureOverflow()
}

function toggleExpanded() {
  expanded.value = !expanded.value
  if (!expanded.value) void nextTick().then(measureOverflow)
}

onMounted(() => {
  measureOverflow()
  window.addEventListener('resize', onResize)
})

onBeforeUnmount(() => {
  window.removeEventListener('resize', onResize)
})

watch(
  () => [props.run.status, props.run.answer],
  async () => {
    await nextTick()
    measureOverflow()
  },
)
</script>

<template>
  <div class="run-card" :class="run.status">
    <div class="run-head">
      <div class="run-head-main">
        <span class="run-title" :title="run.expert">{{ run.expert }}</span>
        <span class="badge" :class="badge.cls">{{ badge.text }}</span>
        <span v-if="run.model" class="model-chip" :title="'这一轮用的模型：' + run.model">
          {{ run.model }}
        </span>
        <span v-if="showBatch || showLoop" class="run-sub">
          <template v-if="showBatch">批次 {{ run.batchIndex }}/{{ run.batchTotal }}</template>
          <span v-if="showBatch && showLoop" class="meta-dot" aria-hidden="true">·</span>
          <span
            v-if="showLoop"
            :title="'自动循环第 ' + run.loopRound + ' 轮触发' + (run.auto ? '：' + run.auto : '')"
          >
            自动第 {{ run.loopRound }} 轮
          </span>
        </span>
        <div class="run-meta">
          <span>{{ formatTime(run.startedAt) }}</span>
          <template v-if="duration">
            <span class="meta-dot" aria-hidden="true">·</span>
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
    </div>

    <div class="run-body">
      <div class="prompt-bar">
        <p class="prompt-text" :title="run.prompt">{{ run.prompt }}</p>
        <button
          class="copy-btn"
          type="button"
          title="复制这条测试语句"
          aria-label="复制这条测试语句"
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
      </div>

      <template v-if="run.status === 'running'">
        <div class="steps"><span class="dotpulse" aria-hidden="true" />{{ runningText }}</div>
      </template>

      <template v-else-if="run.status === 'error'">
        <div class="err-box">{{ run.stepText || '失败' }}：{{ run.error || '未知错误' }}</div>
        <div v-if="run.hint" class="hint-box">
          <span class="hint-label">提示</span>{{ run.hint }}
        </div>
      </template>

      <template v-else>
        <div class="answer">
          <div class="answer-head">
            <span class="answer-label">回答</span>
            <button
              v-if="run.answer"
              class="copy-btn"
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
          </div>
          <div
            :id="answerId"
            ref="answerEl"
            class="answer-text"
            :class="{ clamped: !expanded, empty: !run.answer }"
          >
            {{ run.answer || '（空）' }}
          </div>
          <button
            v-if="hasOverflow"
            class="more-btn"
            type="button"
            :aria-expanded="expanded"
            :aria-controls="answerId"
            @click="toggleExpanded"
          >
            {{ expanded ? '收起' : '展开全文' }}
          </button>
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
  padding: 9px 14px;
  background: #fbfcfd;
  border-bottom: 1px solid var(--line);
}

.run-head-main {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.run-title {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 600;
  font-size: 13px;
}

.model-chip {
  flex: 0 0 auto;
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 11px;
  color: var(--brand);
  border: 1px solid #c8d2ff;
  background: var(--brand-weak);
  border-radius: 999px;
  padding: 1px 7px;
}

.run-meta {
  margin-left: auto;
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--text-3);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.meta-dot {
  color: var(--line-strong);
}

.run-sub {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex: 0 0 auto;
  color: var(--text-3);
  font-size: 11px;
  white-space: nowrap;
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
  display: flex;
  flex-direction: column;
  gap: 9px;
  padding: 9px 14px 11px;
}

.prompt-bar {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  padding: 7px 4px 7px 10px;
  background: #f7f8fa;
  border-left: 2px solid var(--line-strong);
  border-radius: 8px;
}

.prompt-text {
  flex: 1 1 auto;
  min-width: 0;
  margin: 0;
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-2);
  white-space: pre-wrap;
  overflow: hidden;
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  word-break: break-word;
}

.copy-btn {
  flex: 0 0 auto;
  appearance: none;
  border: 0;
  background: transparent;
  color: var(--text-3);
  width: 24px;
  height: 24px;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
  transition: 0.15s ease;
}

.copy-btn svg {
  width: 14px;
  height: 14px;
}

.copy-btn:hover {
  background: rgba(0, 0, 0, 0.06);
  color: var(--text);
}

.answer {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.answer-head {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 22px;
}

.answer-label {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-3);
  letter-spacing: 0.3px;
}

.answer-head .copy-btn {
  margin-left: auto;
}

.answer-text {
  font-size: 13px;
  line-height: 1.75;
  color: var(--text);
  white-space: pre-wrap;
  word-break: break-word;
}

.answer-text.clamped {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 5;
  overflow: hidden;
  /* 长回答默认只预览 5 行，避免一屏只能看一条 */
}

.answer-text.empty {
  color: var(--text-3);
}

.more-btn {
  align-self: flex-start;
  appearance: none;
  border: 0;
  background: none;
  color: var(--brand);
  font-size: 12px;
  padding: 2px 0;
  cursor: pointer;
}

.more-btn:hover {
  text-decoration: underline;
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

.hint-label {
  font-weight: 600;
  margin-right: 6px;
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

  .model-chip {
    color: #a9bcff;
    border-color: #33406b;
    background: var(--brand-weak);
  }

  .prompt-bar {
    background: #1f232b;
    border-left-color: #3a4250;
  }

  .copy-btn:hover {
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
