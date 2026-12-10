<script setup lang="ts">
import { computed, onMounted, onUnmounted, shallowRef, watch } from 'vue'
import type { LoopState } from '@/api/types'

const props = defineProps<{ loop: LoopState }>()

const emit = defineEmits<{
  toggle: [payload: { enabled: boolean; intervalMin: number }]
}>()

const intervalMin = shallowRef(props.loop.intervalMin || 5)
const nowMs = shallowRef(Date.now())
let ticker: ReturnType<typeof setInterval> | null = null

watch(
  () => props.loop.intervalMin,
  (value) => {
    if (value && document.activeElement?.tagName !== 'INPUT') intervalMin.value = value
  },
)

onMounted(() => {
  ticker = setInterval(() => {
    nowMs.value = Date.now()
  }, 1000)
})

onUnmounted(() => {
  if (ticker) clearInterval(ticker)
})

function toggle() {
  emit('toggle', { enabled: !props.loop.enabled, intervalMin: intervalMin.value || 5 })
}

function onIntervalChange() {
  // 改间隔也要同步给后端（关闭状态下只记住数值）
  emit('toggle', { enabled: props.loop.enabled, intervalMin: intervalMin.value || 5 })
}

const countdown = computed(() => {
  const next = props.loop.nextRunAt
  if (!next) return ''
  const left = Math.max(0, Math.round((next - nowMs.value) / 1000))
  const minutes = Math.floor(left / 60)
  return '下次 ' + (minutes ? minutes + ' 分 ' : '') + (left % 60) + ' 秒后'
})

// 后端 note 里只有「失败 / 停止 / 暂停」这类需要用户知道的消息才上屏，其余只做悬停提示
const problemNote = computed(() =>
  /失败|停止|暂停|没有|错误|异常/.test(props.loop.note) ? props.loop.note : '',
)

// 「已跑 N 轮」这类统计落在右侧记录里（卡片上的「自动 · 第 N 轮」），
// 左边只留「下一次什么时候跑」和真正需要提醒的异常，不再显示临时数字
const statusText = computed(() => {
  if (problemNote.value) return problemNote.value
  return props.loop.enabled ? countdown.value : ''
})

const switchTitle = computed(() =>
  props.loop.enabled
    ? '停止自动循环'
    : '按间隔自动测试；关掉窗口会收进托盘继续跑',
)
</script>

<template>
  <div class="auto" :class="{ on: loop.enabled }">
    <span id="auto-loop-label" class="auto-title" :title="switchTitle">自动循环</span>

    <button
      class="switch"
      type="button"
      role="switch"
      :aria-checked="loop.enabled"
      aria-labelledby="auto-loop-label"
      :title="switchTitle"
      @click="toggle"
    >
      <span class="knob" aria-hidden="true" />
    </button>

    <span class="auto-every">
      <span class="auto-unit">每</span>
      <input
        v-model.number="intervalMin"
        class="interval"
        type="number"
        min="1"
        step="1"
        inputmode="numeric"
        title="自动循环间隔（分钟）"
        aria-label="自动循环间隔（分钟）"
        @change="onIntervalChange"
      />
      <span class="auto-unit">分钟</span>
    </span>

    <span
      v-if="statusText"
      class="auto-status"
      :class="{ warn: problemNote }"
      :title="loop.note || undefined"
    >
      {{ statusText }}
    </span>
  </div>
</template>

<style scoped>
.auto {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  min-width: 0;
}

.auto-title {
  flex: 0 0 auto;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
  white-space: nowrap;
}

.auto.on .auto-title {
  color: var(--ok);
}

/* 开关 */
.switch {
  flex: 0 0 auto;
  position: relative;
  width: 34px;
  height: 19px;
  padding: 0;
  border: 1px solid #c9d0da;
  border-radius: 999px;
  background: #dfe4eb;
  cursor: pointer;
  transition: 0.18s ease;
}

.switch[aria-checked='true'] {
  background: #12a06a;
  border-color: #12a06a;
}

.switch::after {
  /* 视觉上只有 19px 高，命中区补到 35px，免得点不准 */
  content: '';
  position: absolute;
  inset: -8px -6px;
  border-radius: 999px;
}

.switch:focus-visible {
  outline: 2px solid var(--brand);
  outline-offset: 2px;
}

.switch .knob {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 13px;
  height: 13px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 1px 2px rgba(16, 24, 40, 0.25);
  transition: transform 0.18s ease;
}

.switch[aria-checked='true'] .knob {
  transform: translateX(15px);
}

/* 间隔 */
.auto-every {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex: 0 0 auto;
}

.auto-unit {
  font-size: 12px;
  color: var(--text-3);
  white-space: nowrap;
}

.interval {
  width: 46px;
  height: 26px;
  padding: 2px 4px;
  border-radius: 7px;
  font-size: 12.5px;
  text-align: center;
  font-variant-numeric: tabular-nums;
  appearance: textfield;
  -moz-appearance: textfield;
}

.interval::-webkit-outer-spin-button,
.interval::-webkit-inner-spin-button {
  appearance: none;
  -webkit-appearance: none;
  margin: 0;
}

.auto-status {
  flex: 1 1 auto;
  min-width: 0;
  font-size: 12px;
  color: var(--ok);
  line-height: 1.5;
}

.auto-status.warn {
  color: var(--warn);
}

@media (prefers-color-scheme: dark) {
  .switch {
    background: #2a2f38;
    border-color: #3a4250;
  }

  .switch .knob {
    background: #e8ebf0;
  }

  .switch[aria-checked='true'] {
    background: #12a06a;
    border-color: #12a06a;
  }
}
</style>
