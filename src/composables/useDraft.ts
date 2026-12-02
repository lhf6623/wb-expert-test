// 表单草稿（专家列表 + 测试语句）：编辑发生在 RunForm，所以放成应用级单例，
// 避免父子之间来回转发。
import { readonly, shallowRef } from 'vue'

function createDraft() {
  const experts = shallowRef<string[]>([])
  const expertInput = shallowRef('')
  const prompt = shallowRef('')

  /** 添加一个专家；重复或为空返回 false */
  function addExpert(name: string): boolean {
    const trimmed = name.trim()
    if (!trimmed) return false
    if (experts.value.includes(trimmed)) {
      expertInput.value = ''
      return false
    }
    experts.value = [...experts.value, trimmed]
    expertInput.value = ''
    return true
  }

  function removeExpert(name: string) {
    experts.value = experts.value.filter((item) => item !== name)
  }

  function setExperts(names: string[]) {
    experts.value = [...names]
  }

  return {
    experts: readonly(experts),
    expertInput,
    prompt,
    addExpert,
    removeExpert,
    setExperts,
  }
}

export type DraftStore = ReturnType<typeof createDraft>

let instance: DraftStore | null = null

export function useDraft(): DraftStore {
  if (!instance) instance = createDraft()
  return instance
}
