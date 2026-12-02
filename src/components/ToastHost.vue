<script setup lang="ts">
import { useToast } from '@/composables/useToast'

const { message, visible } = useToast()
</script>

<template>
  <div v-if="visible" class="toast">{{ message }}</div>
</template>

<style scoped>
.toast {
  position: fixed;
  left: 50%;
  bottom: 28px;
  transform: translateX(-50%);
  background: #1c2028;
  color: #fff;
  padding: 10px 16px;
  border-radius: 10px;
  font-size: 13px;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.18);
  z-index: 50;
  max-width: 80vw;
}

@media (prefers-color-scheme: dark) {
  .toast {
    background: #2b313b;
    color: #f2f5fa;
  }
}
</style>
