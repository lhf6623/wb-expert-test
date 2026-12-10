<script setup lang="ts">
import { computed } from 'vue'
import type { EnvInfo } from '@/api/types'

const props = defineProps<{
  env: EnvInfo
  restarting?: boolean
}>()

const emit = defineEmits<{
  restart: []
}>()

/** 端口输入框的值：和父组件双向绑定，重启 WorkBuddy 时用的就是它 */
const port = defineModel<string>('port', { required: true })

const stateText = computed(() => {
  if (props.restarting) return '重启中…'
  if (props.env.cdp) return '已连接'
  if (props.env.running) return '通道未开'
  if (!props.env.installed) return '未找到'
  return '未启动'
})

const stateClass = computed(() => {
  if (props.restarting) return 'busy'
  if (props.env.cdp) return 'ok'
  // 进程在、只是没开调试端口：给黄色警告，不要用红色当成故障
  if (props.env.running) return 'warn'
  // 没安装是真的没法跑；没启动只是还没开，用中性灰
  if (!props.env.installed) return 'bad'
  return 'idle'
})

const statusTitle = computed(() => {
  const bits: string[] = []
  if (props.restarting) {
    bits.push('正在重启 WorkBuddy…')
  } else if (props.env.cdp) {
    bits.push('WorkBuddy 自动化通道在线（端口 ' + props.env.port + '）')
  } else if (!props.env.installed) {
    bits.push('没找到 WorkBuddy.exe')
  } else if (!props.env.running) {
    bits.push('WorkBuddy 没在运行')
  } else {
    bits.push('WorkBuddy 在运行，但自动化通道没开（需要带调试端口重启）')
  }
  if (props.env.appTitle) bits.push('页面：' + props.env.appTitle)
  const probe = props.env.probe
  if (probe?.via) bits.push('判断依据：' + (probe.via === 'cdp' ? '调试端口在线' : probe.via))
  if (probe?.process === false) bits.push('进程探测未命中')
  if (probe?.conclusive === false) bits.push('进程探测不可用')
  if (probe?.errors?.length) bits.push(...probe.errors.slice(0, 3))
  return bits.join('\n')
})

const portNumber = computed<number | null>(() => {
  const n = Number(port.value)
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? n : null
})

const portDirty = computed(() => portNumber.value !== null && portNumber.value !== props.env.port)

const portInvalid = computed(() => port.value !== '' && portNumber.value === null)

const restartTitle = computed(() => {
  if (portNumber.value === null) return '端口需在 1 – 65535 之间'
  return (
    (portDirty.value ? '按端口 ' + portNumber.value + ' 重启 WorkBuddy' : '重启 WorkBuddy') +
    '（会先关掉当前实例再启动）'
  )
})

const portHint = '端口范围 1–65535，只连 127.0.0.1。改完端口直接点「重启」，会先关掉当前实例再按新端口启动。'

/** 只留数字、去掉多余前导 0、最多 5 位；5 位时超出范围的直接收到 65535 */
function cleanPort(value: string): string {
  const digits = value.replace(/\D+/g, '').slice(0, 5)
  const cleaned = digits.replace(/^0+(?=\d)/, '')
  return cleaned.length === 5 && Number(cleaned) > 65535 ? '65535' : cleaned
}

function onPortInput(event: Event) {
  const input = event.target as HTMLInputElement
  const cleaned = cleanPort(input.value)
  if (input.value !== cleaned) input.value = cleaned
  port.value = cleaned
}

function onPortBlur() {
  if (!port.value) {
    port.value = String(props.env.port || 9333)
    return
  }
  const n = Number(port.value)
  if (!Number.isInteger(n) || n < 1) {
    port.value = '1'
  } else if (n > 65535) {
    port.value = '65535'
  } else {
    port.value = String(n)
  }
}

function onPortEnter(event: KeyboardEvent) {
  // 回车只负责把输入框里的值落到模型上；重不重启由用户点按钮决定
  const input = event.target as HTMLInputElement
  input.blur()
}
</script>

<template>
  <div class="connect">
    <span class="connect-app-group" :title="statusTitle">
      <span class="connect-app">WorkBuddy</span>
      <span class="connect-status" :class="stateClass">
        <i class="connect-dot" aria-hidden="true" />
        <span class="connect-text">{{ stateText }}</span>
      </span>
    </span>

    <label
      class="port-field"
      :class="{ dirty: portDirty, invalid: portInvalid }"
      :title="portHint"
    >
      <span class="port-caption">端口</span>
      <input
        id="wb-cdp-port"
        :value="port"
        class="port-input"
        type="text"
        inputmode="numeric"
        pattern="[0-9]*"
        maxlength="5"
        autocomplete="off"
        spellcheck="false"
        placeholder="9333"
        :aria-invalid="portInvalid || undefined"
        :disabled="restarting"
        @input="onPortInput"
        @blur="onPortBlur"
        @keydown.enter.prevent="onPortEnter"
      />
    </label>

    <span v-if="portInvalid" class="limit-note" title="端口范围：1 – 65535">1–65535</span>
    <span
      v-else-if="portDirty && !restarting"
      class="dirty-note"
      title="端口已改，点「重启」生效"
    >待重启</span>

    <button
      class="btn small connect-btn"
      type="button"
      :disabled="restarting || !portNumber"
      :title="restartTitle"
      aria-label="重启 WorkBuddy"
      @click="emit('restart')"
    >
      {{ restarting ? '重启中…' : '重启' }}
    </button>
  </div>
</template>

<style scoped>
.connect {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  min-width: 0;
}

.connect-app-group {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.connect-app {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-2);
  white-space: nowrap;
}

.connect-status {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  font-size: 12.5px;
  font-weight: 550;
  color: var(--text-2);
  white-space: nowrap;
}

.connect-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  flex: 0 0 auto;
  background: var(--text-3);
}

.connect-status.ok {
  color: var(--ok);
}

.connect-status.ok .connect-dot {
  background: var(--ok);
  box-shadow: 0 0 0 3px rgba(23, 133, 91, 0.14);
}

.connect-status.warn {
  color: var(--warn);
}

.connect-status.warn .connect-dot {
  background: var(--warn);
}

.connect-status.bad {
  color: var(--err);
}

.connect-status.bad .connect-dot {
  background: var(--err);
}

.connect-status.busy {
  color: var(--brand);
}

.connect-status.busy .connect-dot {
  background: var(--brand);
  animation: pulse 1.1s ease-in-out infinite;
}

.connect-text {
  max-width: 160px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.port-field {
  display: inline-flex;
  align-items: center;
  height: 32px;
  border: 1px solid var(--line-strong);
  border-radius: 9px;
  background: #fff;
  overflow: hidden;
  transition: 0.15s ease;
}

.port-field:focus-within {
  border-color: var(--brand);
  box-shadow: 0 0 0 3px rgba(47, 92, 246, 0.13);
}

.port-field.dirty {
  border-color: #e0a23c;
}

.port-field.invalid {
  border-color: var(--err);
}

.port-caption {
  display: inline-flex;
  align-items: center;
  height: 100%;
  padding: 0 8px 0 10px;
  font-size: 11.5px;
  color: var(--text-3);
  background: #f7f8fa;
  border-right: 1px solid var(--line);
  white-space: nowrap;
}

.port-input {
  width: 70px;
  height: 100%;
  padding: 0 8px;
  border: 0;
  border-radius: 0;
  background: transparent;
  font-size: 13px;
  font-variant-numeric: tabular-nums;
  text-align: center;
}

.port-input:focus {
  border-color: transparent;
  box-shadow: none;
}

.port-input:disabled {
  color: var(--text-3);
  cursor: not-allowed;
}

.dirty-note {
  font-size: 11px;
  font-weight: 600;
  color: var(--warn);
  background: var(--warn-weak);
  border-radius: 999px;
  padding: 2px 7px;
  white-space: nowrap;
}

.limit-note {
  font-size: 11px;
  font-weight: 600;
  color: var(--err);
  background: var(--err-weak);
  border-radius: 999px;
  padding: 2px 7px;
  white-space: nowrap;
}

.connect-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 32px;
  padding: 0 12px;
  font-size: 12.5px;
}

@media (max-width: 760px) {
  .connect {
    gap: 8px;
  }

  .connect-text {
    max-width: 140px;
  }

  .port-input {
    width: 62px;
  }
}

@media (prefers-color-scheme: dark) {
  .port-field {
    background: #1b1e24;
  }

  .port-caption {
    background: #23272f;
  }
}
</style>
