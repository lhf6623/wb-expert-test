<script setup lang="ts">
import { computed } from 'vue'
import type { LicenseStatus } from '@/api/types'

const props = defineProps<{
  version: string
  license: LicenseStatus
}>()

const emit = defineEmits<{
  reveal: []
  license: []
}>()

const showVersion = computed(() => Boolean(props.version) && props.version !== '0.0.0')

/** 顶栏常驻授权状态：剩余天数 / 试用 / 已过期，点一下打开授权窗口 */
const licenseText = computed(() => {
  const state = props.license.state
  if (state === 'ok' || state === 'expiring') return '授权 ' + props.license.daysLeft + ' 天'
  if (state === 'trial') return '试用 ' + props.license.daysLeft + ' 天'
  if (state === 'expired') return '授权已过期'
  if (state === 'clock_error') return '时间异常'
  return '未授权'
})

const licenseClass = computed(() => {
  const state = props.license.state
  if (state === 'ok') return 'ok'
  if (state === 'expiring') return 'warn'
  if (state === 'trial') return ''
  return 'bad'
})
</script>

<template>
  <header class="topbar">
    <div class="brand" title="改完专家 → 自动召唤 → 自动发送测试语句 → 收回回答">
      <div class="brand-mark" aria-hidden="true">WB</div>
      <h1 class="brand-title">
        专家回归测试台
        <span v-if="showVersion" class="ver">v{{ version }}</span>
      </h1>
    </div>

    <!-- 右边一块：授权状态 + WorkBuddy 连接 + 窗口切换。主按钮留给左侧“开始测试” -->
    <div class="topbar-tools">
      <button
        class="pill license-pill"
        :class="licenseClass"
        type="button"
        :title="license.message"
        @click="emit('license')"
      >
        <i aria-hidden="true" />{{ licenseText }}
      </button>
      <span class="tool-sep" aria-hidden="true" />
      <slot name="connect" />
      <span class="tool-sep" aria-hidden="true" />
      <button
        class="btn ghost small tool-btn"
        type="button"
        title="把 WorkBuddy 窗口切到前台"
        aria-label="把 WorkBuddy 窗口切到前台"
        @click="emit('reveal')"
      >
        切到前台
      </button>
    </div>
  </header>
</template>

<style scoped>
.topbar {
  flex: 0 0 auto;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  padding: 10px 24px;
  background: rgba(255, 255, 255, 0.86);
  backdrop-filter: saturate(180%) blur(12px);
  border-bottom: 1px solid var(--line);
}

.brand {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.brand-mark {
  width: 32px;
  height: 32px;
  border-radius: 9px;
  flex: 0 0 auto;
  background: linear-gradient(135deg, #4f7cff, #2f5cf6 60%, #1e3fbd);
  color: #fff;
  font-weight: 700;
  font-size: 12px;
  letter-spacing: 0.4px;
  display: grid;
  place-items: center;
  box-shadow: 0 3px 10px rgba(47, 92, 246, 0.28);
}

.brand-title {
  margin: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 15.5px;
  font-weight: 650;
  letter-spacing: 0.2px;
  white-space: nowrap;
}

.ver {
  font-size: 10.5px;
  font-weight: 600;
  color: var(--brand);
  background: var(--brand-weak);
  border-radius: 999px;
  padding: 1px 6px;
}

.topbar-tools {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 10px;
  min-width: 0;
  flex-wrap: wrap;
}

.tool-sep {
  flex: 0 0 auto;
  width: 1px;
  height: 18px;
  background: var(--line);
  margin: 0 2px;
}

.tool-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 32px;
  padding: 0 11px;
  font-size: 12.5px;
}

.license-pill {
  appearance: none;
  border: 1px solid transparent;
  cursor: pointer;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
}

.license-pill:hover {
  filter: brightness(0.97);
}

.license-pill:focus-visible {
  outline: 2px solid var(--brand);
  outline-offset: 2px;
}

@media (max-width: 1080px) {
  .topbar {
    padding: 10px 16px;
  }
}

@media (max-width: 980px) {
  .topbar {
    flex-wrap: wrap;
    align-items: flex-start;
  }

  .topbar-tools {
    width: 100%;
    justify-content: flex-start;
  }
}

@media (prefers-color-scheme: dark) {
  .topbar {
    background: rgba(20, 22, 26, 0.9);
  }

  .brand-mark {
    box-shadow: 0 3px 12px rgba(80, 120, 255, 0.32);
  }
}
</style>
