<script setup lang="ts">
import { computed, ref } from 'vue'
import type { Run } from '@/api/types'
import RunCard from './RunCard.vue'

const props = defineProps<{ runs: Run[] }>()

const emit = defineEmits<{
  remove: [id: string]
  copyPrompt: [text: string]
  copyAnswer: [run: Run]
}>()

/** 一次最多渲染这么多条，避免记录多了以后一次铺开卡顿 */
const PAGE_SIZE = 50

const visibleCount = ref(PAGE_SIZE)

const shownRuns = computed(() => props.runs.slice(0, visibleCount.value))
const remaining = computed(() => Math.max(0, props.runs.length - visibleCount.value))
const nextBatch = computed(() => Math.min(PAGE_SIZE, remaining.value))

function showMore() {
  visibleCount.value += PAGE_SIZE
}

function collapse() {
  visibleCount.value = PAGE_SIZE
}
</script>

<template>
  <div v-if="runs.length" class="runs">
    <RunCard
      v-for="run in shownRuns"
      :key="run.id"
      :run="run"
      @remove="emit('remove', $event)"
      @copy-prompt="emit('copyPrompt', $event)"
      @copy-answer="emit('copyAnswer', $event)"
    />

    <div v-if="runs.length > PAGE_SIZE" class="more">
      <span class="muted">已显示 {{ shownRuns.length }} / {{ runs.length }} 条</span>
      <button v-if="remaining" class="btn small" type="button" @click="showMore">
        再显示 {{ nextBatch }} 条
      </button>
      <button v-else class="btn ghost small" type="button" @click="collapse">收起</button>
    </div>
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

.more {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 12px;
  padding: 8px 0 4px;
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
