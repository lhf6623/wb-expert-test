<script setup lang="ts">
import { onMounted, shallowRef } from 'vue'

interface StateResponse {
  version?: string
}

const version = shallowRef('')
const status = shallowRef<'checking' | 'ok' | 'down'>('checking')

async function probe() {
  status.value = 'checking'
  try {
    const res = await fetch('/api/state')
    if (!res.ok) throw new Error('HTTP ' + res.status)
    const data = (await res.json()) as StateResponse
    version.value = data.version ?? ''
    status.value = 'ok'
  } catch {
    status.value = 'down'
  }
}

onMounted(probe)
</script>

<template>
  <main class="shell">
    <h1 class="title">WorkBuddy 专家回归测试台</h1>
    <p class="lead">Vue 3 + TypeScript + Vite 脚手架已就绪，界面正在按组件边界迁移。</p>
    <p class="probe">
      <span class="dot" :class="status" />
      <span v-if="status === 'ok'">后端已连接<template v-if="version"> · v{{ version }}</template></span>
      <span v-else-if="status === 'down'">后端未连接（先跑 node server.mjs）</span>
      <span v-else>连接后端…</span>
    </p>
  </main>
</template>

<style scoped>
.shell {
  max-width: 720px;
  margin: 0 auto;
  padding: 64px 24px;
}

.title {
  margin: 0 0 8px;
  font-size: 22px;
}

.lead {
  margin: 0 0 24px;
  color: var(--color-muted);
}

.probe {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0;
}

.dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--color-muted);
}

.dot.ok {
  background: var(--color-ok);
}

.dot.down {
  background: var(--color-bad);
}
</style>
