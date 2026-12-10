<script setup lang="ts">
import { computed, onMounted, onUnmounted, shallowRef, watch } from 'vue'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { ApiError } from '@/api/client'
import type { LicenseStatus, LoopInput, Run, RunTestInput } from '@/api/types'
import { useAppState } from '@/composables/useAppState'
import { useToast } from '@/composables/useToast'
import TopBar from './components/TopBar.vue'
import ExeBanner from './components/ExeBanner.vue'
import NoticeBanner from './components/NoticeBanner.vue'
import RunForm from './components/RunForm.vue'
import PortPanel from './components/PortPanel.vue'
import RunList from './components/RunList.vue'
import LicenseDialog from './components/LicenseDialog.vue'
import ToastHost from './components/ToastHost.vue'

type SaveReason = 'saved' | 'removed' | 'cleared'

const store = useAppState()
const toast = useToast()

const { env, experts, config, runs, loop, license, version, loaded, isRunning, lastError, start, stop } =
  store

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
const readingModels = shallowRef(false)
const notice = shallowRef<{ text: string; actionText: string } | null>(null)

/** 授权窗口：手动打开（看剩余天数）或被锁定时强制打开 */
const showLicense = shallowRef(false)
const licenseLocked = computed(
  () => loaded.value && !['ok', 'trial', 'expiring'].includes(license.value.state),
)
const showLicenseBanner = computed(() => {
  if (!loaded.value) return false
  const state = license.value.state
  return state === 'expiring' || (state === 'trial' && license.value.daysLeft <= 3)
})

watch(licenseLocked, (locked) => {
  if (locked) showLicense.value = true
})

const showExeBanner = computed(() => loaded.value && !env.value.installed && !exeDismissed.value)

/** 记录里失败几条：放在标题右边，不用翻列表找红色状态 */
const failedCount = computed(() => runs.value.filter((run) => run.status === 'error').length)

/** 只看失败：失败可能排在很后面的记录里，点标题右边的红标签直接筛出来 */
const onlyFailed = shallowRef(false)
const shownRuns = computed(() =>
  onlyFailed.value ? runs.value.filter((run) => run.status === 'error') : runs.value,
)

watch(failedCount, (count) => {
  if (!count) onlyFailed.value = false
})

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
  if (error instanceof ApiError && error.code === 'LICENSE_REQUIRED') {
    showLicense.value = true
    toast.show(error.message)
    return
  }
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

async function handleSaveModel(model: string) {
  try {
    await store.saveModel(model)
  } catch {
    // 保存失败不打扰用户：下一次「开始测试」还会再写一次
  }
}

async function handleReadModels() {
  if (readingModels.value) return
  readingModels.value = true
  try {
    const res = await store.readModels()
    if (res.ok) {
      toast.show('已读取 ' + res.models.length + ' 个模型，WorkBuddy 当前是 ' + res.current)
    } else {
      toast.show(res.error || '没读到模型列表')
    }
  } catch (error) {
    reportError(error)
  } finally {
    readingModels.value = false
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

function handleLicenseActivated(status: LicenseStatus) {
  showLicense.value = false
  toast.show('授权已生效：' + status.message)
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
  <TopBar
    :version="version"
    :license="license"
    @reveal="handleReveal"
    @license="showLicense = true"
  >
    <template #connect>
      <PortPanel
        v-model:port="portDraft"
        :env="env"
        :restarting="restarting"
        @restart="handleRestart"
      />
    </template>
  </TopBar>

  <div v-if="showLicenseBanner" class="banner">
    <span>
      {{ license.message }}
      <template v-if="license.holder">（{{ license.holder }}）</template>
    </span>
    <button class="btn primary small" type="button" @click="showLicense = true">输入授权码</button>
  </div>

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
        :reading-models="readingModels"
        @run="handleRun"
        @cancel="handleCancel"
        @invalid="toast.show"
        @save-prompts="handleSavePrompts"
        @save-experts="handleSaveExperts"
        @save-model="handleSaveModel"
        @read-models="handleReadModels"
        @set-loop="handleLoop"
      />
    </section>

    <section class="panel results-panel">
      <div class="panel-head results-head">
        <h2>
          测试记录
          <span
            v-if="runs.length"
            class="head-count"
            :title="onlyFailed
              ? '当前显示 ' + shownRuns.length + ' 条 / 共 ' + runs.length + ' 条'
              : '共 ' + runs.length + ' 条记录'"
          >
            {{ onlyFailed ? shownRuns.length + ' / ' + runs.length : runs.length }}
          </span>
        </h2>
        <button
          v-if="failedCount || onlyFailed"
          class="head-fail"
          :class="{ active: onlyFailed }"
          type="button"
          :aria-pressed="onlyFailed"
          :title="onlyFailed ? '回到全部记录' : '只看失败的记录'"
          @click="onlyFailed = !onlyFailed"
        >
          {{ onlyFailed ? '显示全部' : '只看失败 ' + failedCount }}
        </button>
      </div>
      <RunList
        :runs="shownRuns"
        @remove="handleRemove"
        @copy-prompt="handleCopyPrompt"
        @copy-answer="handleCopyAnswer"
      />
    </section>
  </main>

  <LicenseDialog
    v-if="loaded && (licenseLocked || showLicense)"
    :status="license"
    :locked="licenseLocked"
    @close="showLicense = false"
    @activated="handleLicenseActivated"
  />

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

.results-head h2 {
  display: flex;
  align-items: center;
  gap: 6px;
}

.head-count {
  display: inline-grid;
  place-items: center;
  min-width: 20px;
  height: 18px;
  padding: 0 6px;
  border-radius: 999px;
  background: #eef1f5;
  color: var(--text-2);
  font-size: 11px;
  font-weight: 600;
}

.head-fail {
  appearance: none;
  border: 1px solid transparent;
  cursor: pointer;
  font: inherit;
  font-size: 12px;
  font-weight: 600;
  color: var(--err);
  background: var(--err-weak);
  border-radius: 999px;
  padding: 2px 8px;
  white-space: nowrap;
  transition: 0.15s ease;
}

.head-fail:hover {
  border-color: #f3c9c5;
}

.head-fail.active {
  color: var(--brand);
  background: var(--brand-weak);
  border-color: #c8d2ff;
}

.head-fail.active:hover {
  border-color: #aebfff;
}

.head-fail:focus-visible {
  outline: 2px solid var(--brand);
  outline-offset: 2px;
}

@media (prefers-color-scheme: dark) {
  .head-count {
    background: #262b34;
  }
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
