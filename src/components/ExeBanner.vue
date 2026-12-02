<script setup lang="ts">
import { shallowRef, watch } from 'vue'
import type { EnvInfo } from '@/api/types'

const props = defineProps<{ env: EnvInfo }>()

const emit = defineEmits<{
  detect: []
  browse: []
  save: [path: string]
  close: []
}>()

const draft = shallowRef('')

watch(
  () => props.env.exePath,
  (path) => {
    if (!draft.value) draft.value = path
  },
  { immediate: true },
)

function onEnter() {
  const path = draft.value.trim()
  if (path) emit('save', path)
  else emit('detect')
}
</script>

<template>
  <div class="banner">
    <span>没找到 WorkBuddy：请手动指一下它的安装位置</span>
    <input
      v-model="draft"
      class="exe-path"
      placeholder="C:\Program Files\WorkBuddy\WorkBuddy.exe"
      autocomplete="off"
      @keydown.enter="onEnter"
    />
    <button class="btn primary small" @click="emit('detect')">自动检测</button>
    <button class="btn small" @click="emit('browse')">浏览…</button>
    <button class="btn ghost small" @click="emit('close')">关闭</button>
  </div>
</template>

<style scoped>
.exe-path {
  flex: 0 1 340px;
  padding: 6px 10px;
  font-size: 12.5px;
}
</style>
