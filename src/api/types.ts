// 后端（src-tauri/src/models.rs）返回的数据结构。改契约时两边同步。

export type RunStatus = 'running' | 'done' | 'error'

/** WorkBuddy 模型下拉里的一项（name 是页面上显示的名字，也是切换时的匹配键） */
export interface ModelOption {
  name: string
  /** 倍率文案，如 0.15x / 0.00x */
  credits: string
  /** 角标：限时免费 / 订阅优先 / 夜间折扣 */
  badge: string
}

export interface Run {
  id: string
  expert: string
  prompt: string
  /** 这一轮实际用的模型；空 = 没指定，沿用了 WorkBuddy 当时的模型 */
  model?: string
  /** 触发方式：'' 手动 / '定时' / '开启后先跑一轮' / '补跑' */
  auto: string
  status: RunStatus
  /** 当前步骤 key，如 search / summon / wait */
  step: string
  /** 步骤的中文文案，如「等待专家回复」 */
  stepText: string
  startedAt: number
  finishedAt: number | null
  answer: string
  ms: number
  error: string
  hint: string
  conversation: string
  /** 批次信息：一次「开始测试」跑多个专家时共享同一个 batchId */
  batchId?: string | null
  batchIndex?: number | null
  batchTotal?: number | null
  /** 自动循环触发的轮次；手动测试没有（「已跑 N 轮」的统计落在记录里） */
  loopRound?: number | null
  /** 实时阶段文案，如「已完成 18s」 */
  stage?: string
  logs?: string[]
}

export interface ExpertInfo {
  key: string
  name: string
  query: string
  en: string
  version: string
  profession: string
  description: string
  agent: string
}

/** 进程探测的诊断信息（换电脑排查用） */
export interface ProbeInfo {
  process: boolean
  via: string
  conclusive: boolean
  errors: string[]
}

export interface EnvInfo {
  cdp: boolean
  running: boolean
  port: number
  appTitle: string
  exePath: string
  exeSource: string
  installed: boolean
  probe?: ProbeInfo
}

export interface LoopState {
  enabled: boolean
  mode: string
  intervalSec: number
  intervalMin: number
  count: number
  lastTriggerAt: number
  nextRunAt: number
  note: string
  waiting: boolean
}

export interface AppConfig {
  expert: string
  /** 多专家：按顺序逐个测试 */
  experts: string[]
  prompts: string[]
  /** 要切到的模型；空 = 不切换，沿用 WorkBuddy 当前的模型 */
  model: string
  /** 模型候选（「读取模型」会从 WorkBuddy 刷新这一份） */
  models: ModelOption[]
  workbuddyExe: string
  /** WorkBuddy 的 CDP 调试端口（默认 9333） */
  cdpPort: number
  timeoutSec?: number
}

/** 端口连通性测试结果 */
export interface PortTestResult {
  ok: boolean
  port: number
  browser: string
  title: string
  error: string
  env?: EnvInfo | null
}

/** 授权状态：ok / trial / expiring 可用，其余需要激活 */
export interface LicenseStatus {
  state: 'ok' | 'trial' | 'expiring' | 'expired' | 'invalid' | 'missing' | 'clock_error'
  /** 剩余天数（向上取整；过期或无效为 0） */
  daysLeft: number
  /** 到期时间（Unix 秒） */
  expiresAt: number
  /** 本机机器码，申请授权时发给作者 */
  machineCode: string
  holder: string
  plan: string
  /** 直接展示给用户的文案 */
  message: string
  /** offline / 将来的 online */
  source: string
}

/** GET /api/state 的完整响应 */
export interface AppStateSnapshot {
  env: EnvInfo
  experts: ExpertInfo[]
  config: AppConfig
  runs: Run[]
  busy: boolean
  loop: LoopState
  version: string
  license: LicenseStatus
}

export interface RunTestInput {
  experts: string[]
  prompt: string
  /** 要切到的模型；不传则用配置里选的那个 */
  model?: string
}

/** 「读取模型」的结果 */
export interface ModelsResult {
  ok: boolean
  /** 读的时候 WorkBuddy 按钮上显示的模型 */
  current: string
  models: ModelOption[]
  error: string
}

export interface LoopInput {
  enabled: boolean
  intervalMin: number
  experts: string[]
  prompt: string
  /** 每轮要切到的模型；空 = 不切换 */
  model?: string
}
