<script setup lang="ts">
import { computed, onMounted, onUnmounted, shallowRef, watch } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { ApiError } from '@/api/client'
import type { LoopInput, Run, RunTestInput } from '@/api/types'
import { useAppState } from '@/composables/useAppState'
import { useToast } from '@/composables/useToast'
import TopBar from './components/TopBar.vue'
import ExeBanner from './components/ExeBanner.vue'
import NoticeBanner from './components/NoticeBanner.vue'
import RunForm from './components/RunForm.vue'
import PortPanel from './components/PortPanel.vue'
import RunList from './components/RunList.vue'
import ToastHost from './components/ToastHost.vue'

type SaveReason = 'saved' | 'removed' | 'cleared'

const store = useAppState()
const toast = useToast()

const { env, experts, config, runs, loop, version, loaded, isRunning, lastError, start, stop } = store

/** 端口输入框的值：改动后点「重启 WorkBuddy」就用这个端口 */
const portDraft = shallowRef(String(config.value?.cdpPort || 9333))

watch(
  () => config.value?.cdpPort,
  (value) => {
    if (value) portDraft.value = String(value)
  },
  { immediate: true },
)

const exeDismissed = shallowRef(false)
const restarting = shallowRef(false)
const notice = shallowRef<{ text: string; actionText: string } | null>(null)

const showExeBanner = computed(() => loaded.value && !env.value.installed && !exeDismissed.value)

// 首次拿到状态后按需给一条引导（和旧版行为一致：只在启动时提示一次）
watch(
  loaded,
  (isLoaded) => {
    if (!isLoaded || notice.value) return
    if (!env.value.running) {
      notice.value = {
        text: 'WorkBuddy 没在运行。点这里用「自动化通道」把它启动起来。',
        actionText: '启动 WorkBuddy',
      }
    } else if (!env.value.cdp) {
      notice.value = {
        text: 'WorkBuddy 正在运行，但自动化通道没开。重启一次即可（会话记录不会丢）。',
        actionText: '立即重启',
      }
    }
  },
  { immediate: true },
)

watch(lastError, (message) => {
  if (message) toast.show('连不上本地服务：' + message)
})

// 窗口从托盘叫回来时立刻拉一次状态：隐藏期间 WebView2 会降频，
// 不主动刷新的话，界面上可能还停在几分钟前的进度。
let unlistenFocus: (() => void) | undefined

onMounted(async () => {
  start()
  try {
    unlistenFocus = await getCurrentWindow().onFocusChanged(({ payload }) => {
      if (payload) void store.refresh()
    })
  } catch {
    // 纯浏览器里跑（pnpm dev:web）时没有窗口 API，忽略
  }
})

onUnmounted(() => {
  stop()
  unlistenFocus?.()
})

function reportError(error: unknown) {
  if (error instanceof ApiError && error.code === 'NEED_RESTART') {
    notice.value = {
      text: 'WorkBuddy 的自动化通道没开（需要用调试端口启动一次）。',
      actionText: '立即重启',
    }
    return
  }
  toast.show(error instanceof Error ? error.message : String(error))
}

async function handleRun(input: RunTestInput) {
  try {
    await store.runTest(input)
    toast.show('已开始测试，正在驱动 WorkBuddy…')
  } catch (error) {
    reportError(error)
  }
}

async function handleCancel() {
  try {
    await store.cancel()
    toast.show('已请求取消，正在收尾…')
  } catch (error) {
    reportError(error)
  }
}

async function handleRemove(id: string) {
  try {
    await store.removeRun(id)
  } catch (error) {
    reportError(error)
  }
}

async function copyText(text: string, done: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast.show(done)
  } catch {
    toast.show('复制失败，可手动选中文本')
  }
}

async function handleCopyPrompt(text: string) {
  await copyText(text, '语句已复制')
}

async function handleCopyAnswer(run: Run) {
  await copyText(run.answer || '', '回答已复制')
}

async function handleReveal() {
  try {
    await store.reveal()
  } catch (error) {
    reportError(error)
  }
}

function draftPort(): number | undefined {
  const n = Number(portDraft.value)
  return Number.isInteger(n) && n >= 1 && n <= 65535 ? n : undefined
}

async function handleRestart() {
  if (restarting.value) return
  restarting.value = true
  try {
    const res = await store.restartWorkBuddy(draftPort())
    if (res.ok) {
      notice.value = null
      toast.show('WorkBuddy 已带自动化通道重启（端口 ' + res.port + '）')
    } else {
      notice.value = {
        text: '重启了 WorkBuddy，但调试端口没起来，请稍等几秒再点一次。',
        actionText: '再试一次',
      }
    }
  } catch (error) {
    if (error instanceof ApiError && error.code === 'NEED_EXE') {
      exeDismissed.value = false
      notice.value = null
    }
    reportError(error)
  } finally {
    restarting.value = false
  }
}

async function handleSavePrompts(prompts: string[], reason: SaveReason) {
  try {
    await store.savePrompts(prompts)
    toast.show(reason === 'saved' ? '已存为常用语句' : reason === 'removed' ? '已删除这条常用语句' : '常用语句已清空')
  } catch (error) {
    reportError(error)
  }
}

async function handleSaveExperts(experts: string[]) {
  try {
    await store.saveExperts(experts)
  } catch {
    // 保存失败不打扰用户，下次交互会再写入
  }
}

async function handleLoop(input: LoopInput) {
  const wasEnabled = loop.value.enabled
  try {
    await store.setLoop(input)
    if (input.enabled !== wasEnabled) toast.show(input.enabled ? '自动循环已开启' : '自动循环已关闭')
  } catch (error) {
    reportError(error)
  }
}

async function handleRefresh() {
  await store.refresh()
  toast.show('已刷新')
}

async function handleDetectExe() {
  try {
    const res = await store.detectExe()
    if (res.ok) {
      exeDismissed.value = true
      toast.show('已找到 WorkBuddy：' + res.exePath)
    } else {
      toast.show('自动检测没找到，请点「浏览…」手动选 WorkBuddy.exe')
    }
  } catch (error) {
    reportError(error)
  }
}

async function handlePickExe() {
  try {
    const res = await store.pickExe()
    if (res.ok) {
      exeDismissed.value = true
      toast.show('已设置 WorkBuddy 路径')
    } else if (!res.cancelled) {
      toast.show('没有选中文件')
    }
  } catch (error) {
    reportError(error)
  }
}

async function handleSaveExePath(path: string) {
  try {
    await store.saveExePath(path)
    const res = await store.detectExe()
    if (res.ok) {
      exeDismissed.value = true
      toast.show('已找到 WorkBuddy：' + res.exePath)
    } else {
      toast.show('这个路径下没找到 WorkBuddy.exe，检查一下')
    }
  } catch (error) {
    reportError(error)
  }
}
</script>

<template>
  <TopBar :version="version" @reveal="handleReveal">
    <template #connect>
      <PortPanel
        v-model:port="portDraft"
        :env="env"
        :restarting="restarting"
        @restart="handleRestart"
      />
    </template>
  </TopBar>

  <ExeBanner
    v-if="showExeBanner"
    :env="env"
    @detect="handleDetectExe"
    @browse="handlePickExe"
    @save="handleSaveExePath"
    @close="exeDismissed = true"
  />

  <NoticeBanner
    v-if="notice"
    :text="notice.text"
    :action-text="notice.actionText"
    :busy="restarting"
    @action="handleRestart"
    @close="notice = null"
  />

  <main class="layout">
    <section class="panel form-panel">
      <RunForm
        :ready="env.cdp"
        :experts="experts"
        :config="config"
        :loop="loop"
        :is-running="isRunning"
        @run="handleRun"
        @cancel="handleCancel"
        @invalid="toast.show"
        @save-prompts="handleSavePrompts"
        @save-experts="handleSaveExperts"
        @set-loop="handleLoop"
        @refresh="handleRefresh"
      />
    </section>

    <section class="panel results-panel">
      <div class="panel-head">
        <h2>测试记录</h2>
        <span class="muted">{{ runs.length ? runs.length + ' 条记录' : '' }}</span>
      </div>
      <RunList
        :runs="runs"
        @remove="handleRemove"
        @copy-prompt="handleCopyPrompt"
        @copy-answer="handleCopyAnswer"
      />
    </section>
  </main>

  <ToastHost />
</template>

<style scoped>
.layout {
  flex: 1 1 auto;
  min-height: 0;
  display: grid;
  grid-template-columns: minmax(340px, 420px) minmax(0, 1fr);
  gap: 18px;
  padding: 18px 24px 22px;
  align-items: stretch;
  overflow: hidden;
}

.panel {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  padding: 18px;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.form-panel {
  gap: 14px;
  overflow: hidden;
}

.results-panel {
  overflow: hidden;
}

@media (max-width: 1080px) {
  .layout {
    grid-template-columns: 1fr;
    padding: 14px 16px 18px;
    overflow: visible;
  }

  .form-panel,
  .results-panel {
    overflow: visible;
  }
}
</style>
