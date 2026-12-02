<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{ prompts: string[] }>()

const emit = defineEmits<{
  select: [prompt: string]
  remove: [prompt: string]
  clear: []
  save: []
}>()

const count = computed(() => props.prompts.length)
</script>

<template>
  <div class="chips-block">
    <div class="chips-head">
      <span>常用语句 <span class="chips-count">{{ count ? '(' + count + ')' : '' }}</span></span>
      <span class="chips-actions">
        <button v-if="count" class="link-btn" type="button" @click="emit('clear')">清空</button>
        <button class="link-btn" type="button" @click="emit('save')">把当前语句存为常用</button>
      </span>
    </div>

    <div class="chips">
      <span v-if="!count" class="muted">还没有常用语句，写好一条后点右上角保存。</span>
      <div v-for="prompt in prompts" :key="prompt" class="chip-row">
        <button class="chip" type="button" :title="prompt" @click="emit('select', prompt)">
          {{ prompt }}
        </button>
        <button
          class="chip-del"
          type="button"
          title="删除这条常用语句"
          @click="emit('remove', prompt)"
        >
          ×
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.chips-block {
  display: flex;
  flex-direction: column;
  gap: 8px;
  flex: 0 0 auto;
  min-height: 0;
}

.chips-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
}

.chips-count {
  font-weight: 500;
  color: var(--text-3);
}

.chips-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}

.chips {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-height: 0;
  max-height: 158px;
  overflow-y: auto;
  overflow-x: hidden;
  padding-right: 4px;
  scrollbar-width: thin;
  scrollbar-color: var(--line-strong) transparent;
}

.chips::-webkit-scrollbar {
  width: 6px;
}

.chips::-webkit-scrollbar-thumb {
  background: var(--line-strong);
  border-radius: 999px;
}

.chips::-webkit-scrollbar-track {
  background: transparent;
}

.chip-row {
  display: flex;
  gap: 6px;
  align-items: stretch;
  flex: 0 0 auto;
}

.chip-row .chip {
  flex: 1 1 auto;
  min-width: 0;
}

.chip {
  text-align: left;
  width: 100%;
  appearance: none;
  cursor: pointer;
  max-height: 58px;
  flex: 0 0 auto;
  border: 1px solid var(--line);
  background: #fafbfc;
  color: var(--text-2);
  border-radius: 9px;
  padding: 8px 10px;
  font-size: 12px;
  line-height: 1.5;
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}

.chip:hover {
  border-color: #c8d2ff;
  background: var(--brand-weak);
  color: #1f3fbf;
}

.chip-del {
  flex: 0 0 auto;
  width: 28px;
  appearance: none;
  cursor: pointer;
  border: 1px solid var(--line);
  background: #fff;
  color: var(--text-3);
  border-radius: 9px;
  font-size: 15px;
  line-height: 1;
  padding: 0;
  transition: 0.15s ease;
}

.chip-del:hover {
  color: var(--err);
  border-color: #f3c9c5;
  background: var(--err-weak);
}

@media (prefers-color-scheme: dark) {
  .chip {
    background: #1e222a;
    border-color: #333b47;
    color: var(--text-2);
  }

  .chip:hover {
    background: #1d2745;
    border-color: #40508f;
    color: #b9c7ff;
  }

  .chip-del {
    background: #22262e;
    border-color: #333b47;
  }
}
</style>
