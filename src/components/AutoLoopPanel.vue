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
</script>

<template>
  <div class="auto-box" :class="{ on: loop.enabled }">
    <div class="auto-row">
      <button class="auto-btn" :class="{ on: loop.enabled }" type="button" @click="toggle">
        {{ loop.enabled ? '自动循环中 · 点击停止' : '开启自动循环' }}
      </button>
      <span class="auto-label">每</span>
      <input
        v-model.number="intervalMin"
        class="interval"
        type="number"
        min="1"
        step="1"
        @change="onIntervalChange"
      />
      <span class="auto-label">分钟一轮</span>
    </div>
    <div
      v-if="statusText"
      class="auto-status"
      :class="{ warn: problemNote }"
      :title="loop.note || undefined"
    >
      {{ statusText }}
    </div>
    <div
      class="auto-hint"
      title="关闭窗口不会停：会收进系统托盘继续跑，点托盘图标或再点一次应用即可恢复"
    >
      关窗口后在托盘继续跑
    </div>
  </div>
</template>

<style scoped>
.auto-box {
  flex: 0 0 auto;
  border: 1px solid var(--line);
  border-radius: 12px;
  padding: 10px 12px;
  background: #fafbfc;
  display: flex;
  flex-direction: column;
  gap: 8px;
  transition: 0.18s ease;
}

.auto-box.on {
  border-color: #b7e7d2;
  background: #f0fbf6;
}

.auto-row {
  display: flex;
  align-items: center;
  gap: 7px;
}

.auto-label {
  font-size: 12.5px;
  color: var(--text-2);
  white-space: nowrap;
}

.interval {
  width: 66px;
  padding: 6px 9px;
  font-size: 12.5px;
  text-align: center;
  flex: 0 0 auto;
}

.auto-status {
  font-size: 12px;
  color: var(--text-3);
  line-height: 1.5;
}

.auto-box.on .auto-status {
  color: #0f8d5d;
}

.auto-status.warn {
  color: var(--warn);
}

.auto-hint {
  font-size: 11.5px;
  color: var(--text-3);
  line-height: 1.45;
  border-top: 1px dashed var(--line);
  padding-top: 6px;
}

.auto-btn {
  flex: 1 1 auto;
  appearance: none;
  cursor: pointer;
  font: inherit;
  font-size: 13px;
  font-weight: 600;
  letter-spacing: 0.3px;
  padding: 8px 12px;
  border-radius: 10px;
  border: 1px dashed var(--line-strong);
  background: #fff;
  color: var(--text-2);
  transition: 0.18s ease;
  white-space: nowrap;
}

.auto-btn:hover {
  border-color: var(--brand);
  color: var(--brand);
  background: var(--brand-weak);
}

.auto-btn.on {
  border: 1px solid #12a06a;
  background: #12a06a;
  color: #fff;
  box-shadow: 0 2px 8px rgba(18, 160, 106, 0.28);
}

.auto-btn.on:hover {
  background: #0f8d5d;
  border-color: #0f8d5d;
  color: #fff;
}

.auto-btn.on::before {
  content: '';
  display: inline-block;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #fff;
  margin-right: 8px;
  vertical-align: 1px;
  animation: pulse 1.2s ease-in-out infinite;
}

@media (prefers-color-scheme: dark) {
  .auto-box {
    background: #1a1e24;
  }

  .auto-box.on {
    border-color: #1f6b4d;
    background: #122a20;
  }

  .auto-btn {
    background: #22262e;
  }

  .auto-btn.on {
    background: #12a06a;
    border-color: #12a06a;
  }

  .auto-box.on .auto-status {
    color: #4ade80;
  }
}
</style>
