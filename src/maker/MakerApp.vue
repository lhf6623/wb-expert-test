<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { invoke } from '@tauri-apps/api/core'

interface MakerStatus {
  keyPath: string
  keyExists: boolean
  pubkey?: string | null
  machine: string
  ledgerPath: string
}

interface Issued {
  wire: string
  content: string
  defaultName: string
  machine: string
  name: string
  plan: string
  days: number
  iat: number
  exp: number
  expires: string
}

const status = ref<MakerStatus | null>(null)
const loading = ref(false)
const error = ref('')
const machine = ref('')
const name = ref('')
const days = ref(90)
const plan = ref('pro')
const result = ref<Issued | null>(null)
const savedPath = ref('')
const copied = ref(false)
const ledger = ref('')
const showLedger = ref(false)

const keyReady = computed(() => Boolean(status.value?.keyExists))

function messageOf(input: unknown): string {
  return input instanceof Error ? input.message : String(input)
}

async function refresh() {
  try {
    const st = await invoke<MakerStatus>('maker_status')
    status.value = st
    if (!machine.value) machine.value = st.machine
  } catch (err) {
    error.value = messageOf(err)
  }
}

async function keygen() {
  const question =
    '将生成一把新的发码私钥。\n\n' +
    '生成后请立刻备份（密码管理器 / U 盘）；私钥丢了所有已发授权都会作废。\n\n继续吗？'
  if (!window.confirm(question)) return
  loading.value = true
  error.value = ''
  try {
    await invoke('maker_keygen')
    await refresh()
  } catch (err) {
    error.value = messageOf(err)
  } finally {
    loading.value = false
  }
}

async function issue() {
  error.value = ''
  savedPath.value = ''
  if (!machine.value.trim()) {
    error.value = '先填入对方的机器码（在激活窗口里点「复制」发给你）'
    return
  }
  if (!Number.isInteger(days.value) || days.value < 1 || days.value > 3650) {
    error.value = '天数需在 1–3650 之间'
    return
  }
  if (!keyReady.value) {
    error.value = '还没有私钥，先点「生成私钥…」'
    return
  }
  loading.value = true
  try {
    result.value = await invoke<Issued>('maker_issue', {
      input: {
        machine: machine.value.trim(),
        name: name.value.trim(),
        days: days.value,
        plan: plan.value.trim(),
      },
    })
  } catch (err) {
    error.value = messageOf(err)
  } finally {
    loading.value = false
  }
}

async function save() {
  if (!result.value) return
  loading.value = true
  error.value = ''
  try {
    const path = await invoke<string | null>('maker_save', {
      defaultName: result.value.defaultName,
      content: result.value.content,
    })
    if (path) {
      savedPath.value = path
      if (showLedger.value) await loadLedger()
    }
  } catch (err) {
    error.value = messageOf(err)
  } finally {
    loading.value = false
  }
}

async function copyWire() {
  if (!result.value) return
  try {
    await navigator.clipboard.writeText(result.value.wire)
  } catch {
    const area = document.createElement('textarea')
    area.value = result.value.wire
    document.body.appendChild(area)
    area.select()
    document.execCommand('copy')
    area.remove()
  }
  copied.value = true
  window.setTimeout(() => {
    copied.value = false
  }, 1500)
}

async function loadLedger() {
  try {
    ledger.value = await invoke<string>('maker_ledger')
  } catch {
    ledger.value = ''
  }
}

async function openLedger() {
  error.value = ''
  try {
    await invoke('maker_open_ledger')
  } catch (err) {
    error.value = messageOf(err)
  }
}

async function toggleLedger() {
  showLedger.value = !showLedger.value
  if (showLedger.value) await loadLedger()
}

onMounted(refresh)
</script>

<template>
  <div class="maker">
    <header class="head">
      <div class="brandline">
        <div class="mark" aria-hidden="true">WB</div>
        <div>
          <h1>授权生成器</h1>
          <p class="sub">仅作者本机使用 · 私钥丢了所有已发授权都会作废</p>
        </div>
      </div>
      <button
        class="pill key-pill"
        :class="keyReady ? 'ok' : 'bad'"
        type="button"
        :title="status?.keyPath || ''"
        @click="toggleLedger"
      >
        <i aria-hidden="true" />{{ keyReady ? '私钥已就绪' : '未找到私钥' }}
      </button>
    </header>

    <section class="card">
      <div class="field-row">
        <label class="field grow">
          <span>机器码</span>
          <input v-model="machine" spellcheck="false" placeholder="K3M9-7QXA-2BVT-8NHD" />
        </label>
        <button
          class="btn"
          type="button"
          :disabled="!status || loading"
          @click="machine = status?.machine || ''"
        >
          填入本机
        </button>
      </div>

      <div class="field-row">
        <label class="field grow">
          <span>姓名（选填）</span>
          <input v-model="name" :disabled="loading" placeholder="张三" />
        </label>
        <label class="field days">
          <span>天数</span>
          <input v-model.number="days" type="number" min="1" max="3650" :disabled="loading" />
        </label>
        <label class="field plan">
          <span>套餐</span>
          <input v-model="plan" :disabled="loading" placeholder="pro" />
        </label>
      </div>

      <div class="actions">
        <button class="btn primary" type="button" :disabled="loading || !keyReady" @click="issue">
          {{ loading ? '处理中…' : '生成授权' }}
        </button>
        <button class="btn" type="button" :disabled="!result || loading" @click="save">
          保存 .lic…
        </button>
        <button class="btn" type="button" :disabled="!result" @click="copyWire">
          {{ copied ? '已复制' : '复制授权码' }}
        </button>
        <button class="btn ghost" type="button" :disabled="!keyReady" @click="openLedger">
          打开台账
        </button>
        <button class="btn ghost" type="button" @click="toggleLedger">
          {{ showLedger ? '收起台账' : '查看台账' }}
        </button>
      </div>

      <p v-if="error" class="error">{{ error }}</p>
    </section>

    <section v-if="result" class="card result">
      <div class="result-head">
        <h2>已生成</h2>
        <span class="muted">{{ result.expires }} 到期 · {{ result.days }} 天</span>
      </div>
      <div class="meta">
        <span>机器码 <code>{{ result.machine }}</code></span>
        <span>授权给 {{ result.name || '（未署名）' }}</span>
        <span>套餐 {{ result.plan || 'standard' }}</span>
      </div>
      <textarea class="wire" readonly :value="result.wire" rows="3" spellcheck="false" />
      <p class="hint">
        默认文件名：{{ result.defaultName }}
        <template v-if="savedPath"> · 已保存到 {{ savedPath }}</template>
      </p>
    </section>

    <section v-else class="card empty">
      <p>填入对方的机器码和天数，点「生成授权」。机器码在对方激活窗口里，复制发给你即可。</p>
    </section>

    <section v-if="showLedger" class="card">
      <div class="result-head">
        <h2>发放台账</h2>
        <button class="link-btn" type="button" @click="loadLedger">刷新</button>
      </div>
      <pre class="ledger">{{ ledger || '暂无记录' }}</pre>
    </section>

    <footer class="foot">
      <button
        v-if="!keyReady"
        class="btn primary small"
        type="button"
        :disabled="loading"
        @click="keygen"
      >
        生成私钥…
      </button>
      <div class="paths">
        <span>私钥：{{ status?.keyPath || '—' }}</span>
        <span>台账：{{ status?.ledgerPath || '—' }}</span>
      </div>
    </footer>
  </div>
</template>

<style scoped>
.maker {
  height: 100vh;
  overflow-y: auto;
  padding: 20px 24px 26px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.brandline {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}

.mark {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  flex: 0 0 auto;
  background: linear-gradient(135deg, #4f7cff, #2f5cf6 60%, #1e3fbd);
  color: #fff;
  font-weight: 700;
  font-size: 13px;
  letter-spacing: 0.4px;
  display: grid;
  place-items: center;
  box-shadow: 0 3px 10px rgba(47, 92, 246, 0.28);
}

h1 {
  margin: 0;
  font-size: 18px;
  font-weight: 650;
  letter-spacing: 0.2px;
}

.sub {
  margin: 2px 0 0;
  font-size: 12px;
  color: var(--text-3);
}

.key-pill {
  appearance: none;
  border: 1px solid transparent;
  cursor: pointer;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  flex: 0 0 auto;
}

.card {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.field-row {
  display: flex;
  align-items: flex-end;
  gap: 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
}

.field.grow {
  flex: 1 1 auto;
  min-width: 0;
}

.field.days {
  flex: 0 0 96px;
}

.field.plan {
  flex: 0 0 112px;
}

.field input {
  font-weight: 400;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.error {
  margin: 0;
  font-size: 12.5px;
  color: var(--err);
}

.result-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 10px;
}

.result-head h2 {
  margin: 0;
  font-size: 13.5px;
  font-weight: 650;
}

.meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 18px;
  font-size: 12px;
  color: var(--text-2);
}

.meta code {
  font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
}

.wire {
  min-height: 78px;
  font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  font-size: 11.5px;
  line-height: 1.5;
}

.hint {
  margin: 0;
  font-size: 11.5px;
  color: var(--text-3);
  word-break: break-all;
}

.empty p {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-2);
}

.ledger {
  max-height: 190px;
  overflow: auto;
  margin: 0;
  padding: 10px 12px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: #f7f8fa;
  font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
  font-size: 11.5px;
  white-space: pre;
}

.foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-top: auto;
  padding: 0 2px;
}

.paths {
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 11px;
  color: var(--text-3);
  text-align: right;
  word-break: break-all;
}

@media (prefers-color-scheme: dark) {
  .mark {
    box-shadow: 0 3px 12px rgba(80, 120, 255, 0.32);
  }

  .ledger {
    background: #23272f;
  }
}
</style>
