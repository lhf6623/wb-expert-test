<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{ prompts: string[] }>()

const emit = defineEmits<{
  select: [prompt: string]
  remove: [prompt: string]
  clear: []
}>()

const count = computed(() => props.prompts.length)
</script>

<template>
  <div class="saved">
    <span class="saved-label" :title="'已存 ' + count + ' 条，点击可填入测试语句'">常用语句</span>

    <div class="saved-strip">
      <span v-for="prompt in prompts" :key="prompt" class="chip-wrap">
        <button class="chip" type="button" :title="prompt" @click="emit('select', prompt)">
          {{ prompt }}
        </button>
        <button
          class="chip-del"
          type="button"
          title="删除这条常用语句"
          :aria-label="'删除常用语句：' + prompt"
          @click="emit('remove', prompt)"
        >
          ×
        </button>
      </span>
    </div>

    <button class="saved-clear" type="button" title="清空全部常用语句" @click="emit('clear')">清空</button>
  </div>
</template>

<style scoped>
.saved {
  display: flex;
  align-items: center;
  gap: 9px;
  flex: 0 0 auto;
  min-width: 0;
}

.saved-label {
  flex: 0 0 auto;
  font-size: 11.5px;
  color: var(--text-3);
  white-space: nowrap;
}

.saved-strip {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1 1 auto;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  padding: 2px 0;
  scrollbar-width: thin;
  scrollbar-color: var(--line-strong) transparent;
}

.saved-strip::-webkit-scrollbar {
  height: 6px;
}

.saved-strip::-webkit-scrollbar-thumb {
  background: var(--line-strong);
  border-radius: 999px;
}

.saved-strip::-webkit-scrollbar-track {
  background: transparent;
}

.chip-wrap {
  display: inline-flex;
  align-items: center;
  flex: 0 0 auto;
  max-width: 78%;
  border: 1px solid var(--line);
  border-radius: 999px;
  background: #fafbfc;
  overflow: hidden;
}

.chip-wrap:hover {
  border-color: #c8d2ff;
  background: var(--brand-weak);
}

.chip {
  flex: 0 1 auto;
  min-width: 0;
  border: 0;
  border-radius: 0;
  background: none;
  color: var(--text-2);
  padding: 4px 3px 4px 10px;
  font-size: 12px;
  line-height: 1.5;
  text-align: left;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  cursor: pointer;
}

.chip-wrap:hover .chip {
  color: #1f3fbf;
}

.chip-del {
  flex: 0 0 auto;
  width: 22px;
  height: 26px;
  padding: 0;
  border: 0;
  border-left: 1px solid var(--line);
  border-radius: 0;
  background: none;
  color: var(--text-3);
  font-size: 13px;
  line-height: 1;
  cursor: pointer;
}

.chip-del:hover {
  color: var(--err);
  background: var(--err-weak);
}

.saved-clear {
  flex: 0 0 auto;
  appearance: none;
  border: 0;
  background: none;
  color: var(--text-3);
  font-size: 11.5px;
  padding: 0;
  cursor: pointer;
}

.saved-clear:hover {
  color: var(--err);
  text-decoration: underline;
}

@media (prefers-color-scheme: dark) {
  .chip-wrap {
    background: #1e222a;
    border-color: #333b47;
  }

  .chip-wrap:hover {
    background: #1d2745;
    border-color: #40508f;
  }

  .chip-wrap:hover .chip {
    color: #b9c7ff;
  }

  .chip-del {
    border-left-color: #333b47;
  }
}
</style>
