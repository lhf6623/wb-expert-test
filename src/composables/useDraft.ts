// 表单草稿（专家名 + 测试语句）：编辑发生在 RunForm，"复用这条语句" 由 App 写入，
// 所以放成应用级单例，避免父子之间来回转发。
import { readonly, shallowRef } from 'vue'

function createDraft() {
  const expert = shallowRef('')
  const prompt = shallowRef('')

  function setExpert(value: string) {
    expert.value = value
  }

  function setPrompt(value: string) {
    prompt.value = value
  }

  return { expert, prompt, setExpert, setPrompt, readonlyPrompt: readonly(prompt) }
}

export type DraftStore = ReturnType<typeof createDraft>

let instance: DraftStore | null = null

export function useDraft(): DraftStore {
  if (!instance) instance = createDraft()
  return instance
}
