// 通过 Tauri invoke 调 Rust 命令（原来的 8765 HTTP API 已不再使用）。
import { invoke } from '@tauri-apps/api/core'
import type {
  AppConfig,
  AppStateSnapshot,
  EnvInfo,
  LicenseStatus,
  LoopInput,
  LoopState,
  ModelsResult,
  PortTestResult,
  Run,
  RunTestInput,
} from './types'

export interface CommandErrorPayload {
  code?: string
  message?: string
}

export class ApiError extends Error {
  readonly code: string

  constructor(message: string, code = 'INTERNAL') {
    super(message)
    this.name = 'ApiError'
    this.code = code
  }
}

function toApiError(error: unknown): ApiError {
  if (error && typeof error === 'object') {
    const payload = error as CommandErrorPayload
    if (payload.message) return new ApiError(payload.message, payload.code ?? 'INTERNAL')
  }
  return new ApiError(typeof error === 'string' ? error : '调用本地命令失败')
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args)
  } catch (error) {
    throw toApiError(error)
  }
}

export interface RestartOutcome {
  ok: boolean
  port: number
  pid: number
}

export interface DetectOutcome {
  ok: boolean
  exePath: string
  source: string
  env: EnvInfo
}

export interface PickOutcome {
  ok: boolean
  cancelled: boolean
  exePath: string
  env?: EnvInfo | null
}

export const api = {
  state: () => call<AppStateSnapshot>('get_state'),

  runTest: (input: RunTestInput) => call<{ run: Run }>('run_test', { input }),
  cancel: () => call<{ ok: boolean; cancelled: boolean }>('cancel'),
  removeRun: (id: string) => call<{ ok: boolean }>('remove_run', { id }),

  saveConfig: (patch: Partial<AppConfig>) => call<{ ok: boolean; config: AppConfig }>('save_config', { patch }),

  /** 读 WorkBuddy 模型下拉里的模型清单（只读，不会自己改配置） */
  readModels: () => call<ModelsResult>('read_models'),

  setLoop: (input: LoopInput) => call<{ ok: boolean; loop: LoopState }>('set_loop', { input }),

  testPort: (port: number) => call<PortTestResult>('test_port', { port }),

  restart: (port?: number) => call<RestartOutcome>('restart_workbuddy', { port: port ?? null }),
  reveal: () => call<{ ok: boolean }>('reveal'),
  detectExe: () => call<DetectOutcome>('detect_exe'),
  pickExe: () => call<PickOutcome>('pick_exe'),

  /** 用授权码激活（也接受 .lic 文件的 JSON 原文） */
  activateLicense: (code: string) => call<LicenseStatus>('activate_license', { code }),
  /** 选一个 .lic 文件导入；取消返回 null */
  pickLicenseFile: () => call<LicenseStatus | null>('pick_license_file'),
}
