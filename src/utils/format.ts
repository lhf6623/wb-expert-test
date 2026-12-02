// 时间/时长格式化：纯函数，放 utils 而不是 composable。

export function formatTime(timestamp: number): string {
  const date = new Date(timestamp)
  const now = new Date()
  const hm = date.toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' })
  if (date.toDateString() === now.toDateString()) return hm
  return date.toLocaleDateString('zh-CN', { month: '2-digit', day: '2-digit' }) + ' ' + hm
}

export function formatDuration(ms: number): string {
  if (!ms) return ''
  if (ms < 60_000) return (ms / 1000).toFixed(1) + 's'
  return Math.floor(ms / 60_000) + 'm' + Math.round((ms % 60_000) / 1000) + 's'
}

export function formatAgo(timestamp: number): string {
  if (!timestamp) return ''
  const seconds = Math.round((Date.now() - timestamp) / 1000)
  if (seconds < 60) return seconds + ' 秒前'
  if (seconds < 3600) return Math.round(seconds / 60) + ' 分钟前'
  return Math.round(seconds / 3600) + ' 小时前'
}
