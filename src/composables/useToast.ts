// 单条轻提示：show(message) 显示，超时自动隐藏。全局单例。
import { readonly, shallowRef } from 'vue'

const MESSAGE_MS = 2800

function createToast() {
  const message = shallowRef('')
  const visible = shallowRef(false)
  let timer: ReturnType<typeof setTimeout> | null = null

  function show(text: string, ms = MESSAGE_MS) {
    message.value = text
    visible.value = true
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => {
      visible.value = false
      timer = null
    }, ms)
  }

  return { message: readonly(message), visible: readonly(visible), show }
}

export type ToastStore = ReturnType<typeof createToast>

let instance: ToastStore | null = null

export function useToast(): ToastStore {
  if (!instance) instance = createToast()
  return instance
}
