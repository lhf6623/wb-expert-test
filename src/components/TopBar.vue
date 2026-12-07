<script setup lang="ts">
import { computed } from 'vue'

const props = defineProps<{
  version: string
}>()

const emit = defineEmits<{
  reveal: []
}>()

const showVersion = computed(() => Boolean(props.version) && props.version !== '0.0.0')
</script>

<template>
  <header class="topbar">
    <div class="brand">
      <div class="brand-mark">WB</div>
      <div class="brand-text">
        <h1>
          专家回归测试台
          <span v-if="showVersion" class="ver">v{{ version }}</span>
        </h1>
        <p>改完专家 → 自动召唤 → 自动发送测试语句 → 收回回答</p>
      </div>
    </div>

    <!-- 顶部一块：左边品牌，右边 WorkBuddy 连接控制 + 切窗口 -->
    <div class="topbar-tools">
      <slot name="connect" />
      <span class="tool-sep" aria-hidden="true" />
      <button class="btn ghost small tool-btn" title="把 WorkBuddy 窗口切到前台" @click="emit('reveal')">
        切到 WorkBuddy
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
  gap: 18px;
  padding: 12px 24px;
  background: rgba(255, 255, 255, 0.86);
  backdrop-filter: saturate(180%) blur(12px);
  border-bottom: 1px solid var(--line);
}

.topbar-tools {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
  min-width: 0;
  flex-wrap: wrap;
}

.tool-sep {
  flex: 0 0 auto;
  width: 1px;
  height: 20px;
  background: var(--line);
}

.tool-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 32px;
  padding: 0 12px;
  font-size: 12.5px;
}

.brand {
  display: flex;
  align-items: center;
  gap: 12px;
  min-width: 0;
}

.brand-mark {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  flex: 0 0 auto;
  background: linear-gradient(135deg, #4f7cff, #2f5cf6 60%, #1e3fbd);
  color: #fff;
  font-weight: 700;
  font-size: 13px;
  letter-spacing: 0.5px;
  display: grid;
  place-items: center;
  box-shadow: 0 4px 12px rgba(47, 92, 246, 0.3);
}

.brand-text h1 {
  margin: 0;
  font-size: 16px;
  font-weight: 650;
  letter-spacing: 0.2px;
  display: flex;
  align-items: center;
  gap: 8px;
}

.ver {
  font-size: 11px;
  font-weight: 600;
  color: var(--brand);
  background: var(--brand-weak);
  border-radius: 999px;
  padding: 1px 7px;
}

.brand-text p {
  margin: 1px 0 0;
  font-size: 12px;
  color: var(--text-3);
}

@media (max-width: 1180px) {
  .topbar {
    flex-wrap: wrap;
    align-items: flex-start;
  }

  .topbar-tools {
    width: 100%;
    justify-content: flex-start;
  }
}

@media (max-width: 1080px) {
  .topbar {
    padding: 12px 16px;
  }
}

@media (prefers-color-scheme: dark) {
  .topbar {
    background: rgba(20, 22, 26, 0.9);
  }

  .brand-mark {
    box-shadow: 0 4px 14px rgba(80, 120, 255, 0.35);
  }
}
</style>
