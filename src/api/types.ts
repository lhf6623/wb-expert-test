// 后端（src-tauri/src/models.rs）返回的数据结构。改契约时两边同步。

export type RunStatus = 'running' | 'done' | 'error'

export interface Run {
  id: string
  expert: string
  prompt: string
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
  /** 截图地址，如 /shots/xxx.png */
  shot: string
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
  prompts: string[]
  workbuddyExe: string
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
}

export interface RunTestInput {
  expert: string
  prompt: string
}

export interface LoopInput {
  enabled: boolean
  intervalMin: number
  expert: string
  prompt: string
}
