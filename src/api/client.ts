// 本地 Node 服务的类型化客户端。开发时由 Vite 代理到 127.0.0.1:8765。
import type {
  AppConfig,
  AppStateSnapshot,
  EnvInfo,
  LoopInput,
  LoopState,
  Run,
  RunTestInput,
} from './types'

export interface ApiErrorPayload {
  error?: string
  needRestart?: boolean
  needExe?: boolean
  cancelled?: boolean
}

export class ApiError extends Error {
  readonly status: number
  readonly payload: ApiErrorPayload

  constructor(message: string, status: number, payload: ApiErrorPayload = {}) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.payload = payload
  }
}

async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  let res: Response
  try {
    res = await fetch(path, {
      headers: { 'Content-Type': 'application/json' },
      ...init,
    })
  } catch {
    throw new ApiError('连不上本地服务', 0)
  }

  const payload = (await res.json().catch(() => ({}))) as ApiErrorPayload & T
  if (!res.ok) {
    throw new ApiError(payload.error || 'HTTP ' + res.status, res.status, payload)
  }
  return payload as T
}

const post = <T>(path: string, body?: unknown) =>
  request<T>(path, { method: 'POST', body: body === undefined ? undefined : JSON.stringify(body) })

export const api = {
  state: () => request<AppStateSnapshot>('/api/state'),

  runTest: (input: RunTestInput) => post<{ run: Run }>('/api/run', input),
  cancel: () => post<{ ok: boolean; cancelled: boolean }>('/api/cancel'),
  removeRun: (id: string) => request<{ ok: boolean }>('/api/run?id=' + encodeURIComponent(id), { method: 'DELETE' }),

  saveConfig: (patch: Partial<AppConfig>) => post<{ ok: boolean; config: AppConfig }>('/api/config', patch),

  setLoop: (input: LoopInput) => post<{ ok: boolean; loop: LoopState }>('/api/loop', input),

  restart: () => post<{ ok: boolean; port: number }>('/api/restart'),
  reveal: () => post<{ ok: boolean; error?: string }>('/api/reveal'),
  detectExe: () => post<{ ok: boolean; exePath: string; source: string; env: EnvInfo }>('/api/detect-exe'),
  pickExe: () => post<{ ok: boolean; cancelled?: boolean; exePath?: string; env?: EnvInfo }>('/api/pick-exe'),
}
