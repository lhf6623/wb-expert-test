// 应用级唯一状态源：/api/state 快照 + 轮询 + 动作。
// 组件只读这里的派生值、通过 actions 改后端，不直接 fetch。
import { computed, readonly, shallowRef } from 'vue'
import { api } from '@/api/client'
import type {
  AppConfig,
  AppStateSnapshot,
  EnvInfo,
  ExpertInfo,
  LicenseStatus,
  LoopInput,
  LoopState,
  ModelOption,
  Run,
  RunTestInput,
} from '@/api/types'

const POLL_RUNNING_MS = 1200
const POLL_IDLE_MS = 4000
const POLL_ERROR_MS = 3000

const EMPTY_ENV: EnvInfo = {
  cdp: false,
  running: false,
  port: 9333,
  appTitle: '',
  exePath: '',
  exeSource: '',
  installed: false,
}

const EMPTY_CONFIG: AppConfig = {
  expert: '',
  experts: [],
  prompts: [],
  model: '',
  models: [],
  workbuddyExe: '',
  cdpPort: 9333,
}

const EMPTY_LOOP: LoopState = {
  enabled: false,
  mode: 'interval',
  intervalSec: 300,
  intervalMin: 5,
  count: 0,
  lastTriggerAt: 0,
  nextRunAt: 0,
  note: '',
  waiting: false,
}

const EMPTY_LICENSE: LicenseStatus = {
  state: 'missing',
  daysLeft: 0,
  expiresAt: 0,
  machineCode: '',
  holder: '',
  plan: '',
  message: '',
  source: 'offline',
}

function describeError(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

function createAppState() {
  const snapshot = shallowRef<AppStateSnapshot | null>(null)
  const lastError = shallowRef('')

  let timer: ReturnType<typeof setTimeout> | null = null
  let polling = false
  let inFlight = false

  const env = computed(() => snapshot.value?.env ?? EMPTY_ENV)
  const experts = computed<ExpertInfo[]>(() => snapshot.value?.experts ?? [])
  const config = computed(() => snapshot.value?.config ?? EMPTY_CONFIG)
  const runs = computed<Run[]>(() => snapshot.value?.runs ?? [])
  const loop = computed(() => snapshot.value?.loop ?? EMPTY_LOOP)
  const license = computed<LicenseStatus>(() => snapshot.value?.license ?? EMPTY_LICENSE)
  const version = computed(() => snapshot.value?.version ?? '')
  const busy = computed(() => snapshot.value?.busy ?? false)
  const loaded = computed(() => snapshot.value !== null)
  const isRunning = computed(() => busy.value || runs.value.some((run) => run.status === 'running'))

  function schedule(ms: number) {
    if (!polling) return
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      timer = null
      void refresh()
    }, ms)
  }

  async function refresh() {
    if (inFlight) return
    inFlight = true
    try {
      const data = await api.state()
      snapshot.value = data
      lastError.value = ''
      const stillRunning = data.busy || data.runs.some((run) => run.status === 'running')
      schedule(stillRunning ? POLL_RUNNING_MS : POLL_IDLE_MS)
    } catch (error) {
      lastError.value = describeError(error)
      schedule(POLL_ERROR_MS)
    } finally {
      inFlight = false
    }
  }

  function start() {
    if (polling) return
    polling = true
    void refresh()
  }

  function stop() {
    polling = false
    if (timer) {
      clearTimeout(timer)
      timer = null
    }
  }

  async function runTest(input: RunTestInput) {
    await api.runTest(input)
    // 记住这次的选择，下次打开界面还是它
    await api.saveConfig({ experts: input.experts, model: input.model ?? '' }).catch(() => {})
    await refresh()
  }

  async function cancel() {
    await api.cancel()
    await refresh()
  }

  async function removeRun(id: string) {
    await api.removeRun(id)
    const current = snapshot.value
    if (current) snapshot.value = { ...current, runs: current.runs.filter((run) => run.id !== id) }
    await refresh()
  }

  async function savePrompts(prompts: string[]) {
    await api.saveConfig({ prompts })
    const current = snapshot.value
    if (current) snapshot.value = { ...current, config: { ...current.config, prompts } }
    await refresh()
  }

  async function saveExperts(experts: string[]) {
    await api.saveConfig({ experts })
    const current = snapshot.value
    if (current) snapshot.value = { ...current, config: { ...current.config, experts } }
    await refresh()
  }

  async function saveModel(model: string) {
    await api.saveConfig({ model })
    const current = snapshot.value
    if (current) snapshot.value = { ...current, config: { ...current.config, model } }
    await refresh()
  }

  async function saveModels(models: ModelOption[]) {
    await api.saveConfig({ models })
    const current = snapshot.value
    if (current) snapshot.value = { ...current, config: { ...current.config, models } }
    await refresh()
  }

  /** 从 WorkBuddy 读模型清单；读到就顺手存进配置，返回后端结果 */
  async function readModels() {
    const res = await api.readModels()
    if (res.ok) await saveModels(res.models)
    return res
  }

  async function setLoop(input: LoopInput) {
    const res = await api.setLoop(input)
    const current = snapshot.value
    if (current) snapshot.value = { ...current, loop: res.loop }
    await refresh()
  }

  async function restartWorkBuddy(port?: number) {
    const res = await api.restart(port)
    await refresh()
    return res
  }

  async function reveal() {
    await api.reveal()
  }

  async function detectExe() {
    const res = await api.detectExe()
    await refresh()
    return res
  }

  async function pickExe() {
    const res = await api.pickExe()
    await refresh()
    return res
  }

  async function saveExePath(path: string) {
    await api.saveConfig({ workbuddyExe: path })
    await refresh()
  }

  /** 激活授权：先就地更新快照，再刷新一次 */
  async function activateLicense(code: string) {
    const status = await api.activateLicense(code)
    applyLicense(status)
    await refresh()
    return status
  }

  /** 选 .lic 文件导入；取消返回 null */
  async function pickLicenseFile() {
    const status = await api.pickLicenseFile()
    if (status) applyLicense(status)
    await refresh()
    return status
  }

  function applyLicense(status: LicenseStatus) {
    const current = snapshot.value
    if (current) snapshot.value = { ...current, license: status }
  }

  return {
    // 只读派生状态
    env,
    experts,
    config,
    runs,
    loop,
    license,
    version,
    busy,
    loaded,
    isRunning,
    lastError: readonly(lastError),
    // 生命周期
    refresh,
    start,
    stop,
    // 动作
    runTest,
    cancel,
    removeRun,
    savePrompts,
    saveExperts,
    saveModel,
    saveModels,
    readModels,
    setLoop,
    restartWorkBuddy,
    reveal,
    detectExe,
    pickExe,
    saveExePath,
    activateLicense,
    pickLicenseFile,
  }
}

export type AppStateStore = ReturnType<typeof createAppState>

let instance: AppStateStore | null = null

/** 应用级单例：同一个状态源，所有组件共享 */
export function useAppState(): AppStateStore {
  if (!instance) instance = createAppState()
  return instance
}
