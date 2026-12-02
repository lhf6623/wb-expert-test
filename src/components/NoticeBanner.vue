<script setup lang="ts">
defineProps<{
  text: string
  actionText: string
  busy: boolean
}>()

const emit = defineEmits<{
  action: []
  close: []
}>()
</script>

<template>
  <div class="banner">
    <span>{{ text }}</span>
    <button class="btn primary small" :disabled="busy" @click="emit('action')">
      {{ busy ? '处理中…' : actionText }}
    </button>
    <button class="btn ghost small" @click="emit('close')">关闭</button>
  </div>
</template>
