<script setup lang="ts">
import { onMounted, onUnmounted } from 'vue'
import { useAppState } from '@/composables/useAppState'

const { env, version, loaded, lastError, start, stop } = useAppState()

onMounted(start)
onUnmounted(stop)
</script>

<template>
  <main class="shell">
    <h1 class="title">WorkBuddy 专家回归测试台</h1>
    <p class="lead">Vue 3 + TypeScript + Vite 已跑通状态层，界面正在按组件边界迁移。</p>

    <p class="probe">
      <span class="dot" :class="loaded ? (env.running ? 'ok' : 'bad') : ''" />
      <span v-if="loaded">
        {{ env.running ? 'WorkBuddy 已启动' : 'WorkBuddy 未启动' }}
        <template v-if="version"> · v{{ version }}</template>
      </span>
      <span v-else>连接后端…</span>
    </p>

    <p v-if="lastError" class="error">连不上本地服务：{{ lastError }}</p>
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

.dot.bad {
  background: var(--color-bad);
}

.error {
  margin-top: 16px;
  color: var(--color-bad);
}
</style>
