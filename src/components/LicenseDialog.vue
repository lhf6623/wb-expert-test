<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import type { LicenseStatus } from '@/api/types'
import { useAppState } from '@/composables/useAppState'

const props = defineProps<{
  status: LicenseStatus
  /** 授权不可用：不显示关闭按钮，必须激活才能继续 */
  locked: boolean
}>()

const emit = defineEmits<{
  close: []
  activated: [status: LicenseStatus]
}>()

const store = useAppState()
const code = shallowRef('')
const error = shallowRef('')
const busy = shallowRef(false)
const copied = shallowRef(false)

const stateClass = computed(() => {
  const state = props.status.state
  if (state === 'ok' || state === 'trial') return 'ok'
  if (state === 'expiring') return 'warn'
  return 'bad'
})

const expiryText = computed(() => {
  if (!props.status.expiresAt) return ''
  const date = new Date(props.status.expiresAt * 1000)
  const text = date.toLocaleDateString('zh-CN', { year: 'numeric', month: '2-digit', day: '2-digit' })
  if (!props.status.holder) return text + ' 到期'
  return '授权给 ' + props.status.holder + '，' + text + ' 到期'
})

/** 开发模式偶尔会热更新到一半：旧 store 实例上没有新方法，给一句能操作的提示而不是堆栈 */
function storeReady(): boolean {
  if (typeof store.activateLicense === 'function' && typeof store.pickLicenseFile === 'function') {
    return true
  }
  error.value = '界面版本过旧（开发模式热更新没生效），请按 Ctrl+R 刷新窗口后再试'
  return false
}

async function submit() {
  const text = code.value.trim()
  if (!text) {
    error.value = '先把授权码粘贴进来，或直接选择 .lic 文件'
    return
  }
  if (!storeReady()) return
  busy.value = true
  error.value = ''
  try {
    const status = await store.activateLicense(text)
    emit('activated', status)
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function browse() {
  if (!storeReady()) return
  busy.value = true
  error.value = ''
  try {
    const status = await store.pickLicenseFile()
    if (status) emit('activated', status)
  } catch (err) {
    error.value = err instanceof Error ? err.message : String(err)
  } finally {
    busy.value = false
  }
}

async function copyMachine() {
  try {
    await navigator.clipboard.writeText(props.status.machineCode)
    copied.value = true
    window.setTimeout(() => {
      copied.value = false
    }, 1500)
  } catch {
    error.value = '复制失败，请手动选中机器码复制'
  }
}
</script>

<template>
  <div class="license-mask" role="dialog" aria-modal="true" aria-labelledby="license-title">
    <div class="license-card">
      <header class="license-head">
        <h2 id="license-title">{{ locked ? '需要授权' : '授权信息' }}</h2>
        <button v-if="!locked" class="icon-btn" type="button" title="关闭" @click="emit('close')">
          ×
        </button>
      </header>

      <p class="license-message" :class="stateClass">{{ status.message }}</p>
      <p v-if="expiryText && !locked" class="license-expiry">{{ expiryText }}</p>

      <div class="machine-block">
        <div class="machine-label">本机机器码</div>
        <div class="machine-row">
          <code>{{ status.machineCode }}</code>
          <button class="btn small" type="button" @click="copyMachine">
            {{ copied ? '已复制' : '复制' }}
          </button>
        </div>
        <p v-if="locked" class="hint">
          把这个机器码发给作者换一个 .lic 授权文件；也可以直接粘贴授权码。
        </p>
      </div>

      <textarea v-model="code" rows="3" spellcheck="false" placeholder="粘贴授权码（WBL1.…）" />

      <p v-if="error" class="license-error">{{ error }}</p>

      <div class="license-actions">
        <button class="btn" type="button" :disabled="busy" @click="browse">选择授权文件…</button>
        <button class="btn primary" type="button" :disabled="busy || !code.trim()" @click="submit">
          {{ busy ? '处理中…' : '激活' }}
        </button>
      </div>

      <p v-if="locked" class="hint foot">授权过期不会删除测试记录；续期后历史记录照常可用。</p>
    </div>
  </div>
</template>

<style scoped>
.license-mask {
  position: fixed;
  inset: 0;
  z-index: 1000;
  display: grid;
  place-items: center;
  padding: 24px;
  background: rgba(16, 24, 40, 0.45);
  backdrop-filter: blur(2px);
}

.license-card {
  width: min(560px, 100%);
  max-height: 90vh;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 22px;
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 16px;
  box-shadow: 0 18px 48px rgba(16, 24, 40, 0.28);
}

.license-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.license-head h2 {
  margin: 0;
  font-size: 16px;
  font-weight: 650;
}

.license-message {
  margin: 0;
  font-size: 13.5px;
  font-weight: 550;
}

.license-message.ok {
  color: var(--ok);
}

.license-message.warn {
  color: var(--warn);
}

.license-message.bad {
  color: var(--err);
}

.license-expiry {
  margin: -6px 0 0;
  font-size: 12px;
  color: var(--text-2);
}

.machine-block {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  background: #f7f8fa;
  border: 1px dashed var(--line-strong);
  border-radius: 12px;
}

.machine-label {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
}

.machine-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.machine-row code {
  font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  font-size: 15px;
  font-weight: 600;
  letter-spacing: 1px;
  color: var(--text);
}

.hint {
  margin: 0;
  font-size: 12px;
  color: var(--text-3);
}

.hint.foot {
  border-top: 1px solid var(--line);
  padding-top: 10px;
}

.license-error {
  margin: 0;
  font-size: 12.5px;
  color: var(--err);
}

.license-actions {
  display: flex;
  justify-content: flex-end;
  gap: 10px;
}

textarea {
  resize: vertical;
  min-height: 72px;
  font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  font-size: 12px;
}

@media (prefers-color-scheme: dark) {
  .license-mask {
    background: rgba(0, 0, 0, 0.6);
  }

  .machine-block {
    background: #23272f;
  }
}
</style>
