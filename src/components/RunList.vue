<script setup lang="ts">
import type { Run } from '@/api/types'
import RunCard from './RunCard.vue'

defineProps<{ runs: Run[] }>()

const emit = defineEmits<{
  remove: [id: string]
  reuse: [prompt: string]
  copy: [run: Run]
  reveal: []
}>()
</script>

<template>
  <div v-if="runs.length" class="runs">
    <RunCard
      v-for="run in runs"
      :key="run.id"
      :run="run"
      @remove="emit('remove', $event)"
      @reuse="emit('reuse', $event)"
      @copy="emit('copy', $event)"
      @reveal="emit('reveal')"
    />
  </div>
  <div v-else class="empty">
    <div class="empty-mark">◎</div>
    <p>还没有测试记录。左侧选好专家、写好测试语句，点「开始测试」。</p>
  </div>
</template>

<style scoped>
.runs {
  flex: 1 1 auto;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 2px 6px 2px 2px;
  margin-top: 12px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  scrollbar-width: thin;
  scrollbar-color: var(--line-strong) transparent;
}

.runs::-webkit-scrollbar {
  width: 8px;
}

.runs::-webkit-scrollbar-thumb {
  background: var(--line-strong);
  border-radius: 999px;
}

.runs::-webkit-scrollbar-track {
  background: transparent;
}

.runs > .run-card {
  flex: 0 0 auto;
}

.empty {
  flex: 1 1 auto;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  padding: 48px 20px;
  color: var(--text-3);
}

.empty-mark {
  font-size: 28px;
  opacity: 0.5;
  margin-bottom: 8px;
}

.empty p {
  margin: 0;
  font-size: 13px;
}

@media (max-width: 1080px) {
  .runs {
    overflow: visible;
  }
}
</style>
