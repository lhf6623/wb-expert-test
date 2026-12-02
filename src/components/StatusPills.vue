<script setup lang="ts">
import { computed } from 'vue'
import type { EnvInfo } from '@/api/types'

const props = defineProps<{ env: EnvInfo }>()

const appLabel = computed(() => {
  if (!props.env.installed) return '未找到 WorkBuddy'
  return props.env.running ? 'WorkBuddy 已启动' : 'WorkBuddy 未启动'
})

const appClass = computed(() => (props.env.installed && props.env.running ? 'ok' : 'bad'))

// 悬停能看到判断依据，换电脑排查时不用猜
const appTitle = computed(() => {
  const probe = props.env.probe
  const bits: string[] = []
  if (probe?.via) bits.push('判断依据：' + (probe.via === 'cdp' ? '调试端口在线' : probe.via))
  if (probe?.process === false) bits.push('进程探测未命中')
  if (probe?.conclusive === false) bits.push('进程探测不可用')
  if (probe?.errors?.length) bits.push(...probe.errors)
  return bits.length ? bits.join('\n') : 'WorkBuddy 运行状态'
})

const cdpLabel = computed(() =>
  props.env.cdp ? '自动化通道就绪 :' + props.env.port : '自动化通道未开启',
)
</script>

<template>
  <div class="status-group">
    <span class="pill" :class="appClass" :title="appTitle"><i />{{ appLabel }}</span>
    <span class="pill" :class="env.cdp ? 'ok' : 'bad'"><i />{{ cdpLabel }}</span>
  </div>
</template>

<style scoped>
.status-group {
  display: flex;
  gap: 8px;
}
</style>
