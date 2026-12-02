// 把 release 构建的可执行文件复制到 dist-app/，做便携版（Tauri 已把前端打进 exe）
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const exe = path.join(root, 'src-tauri', 'target', 'release', 'wb-expert-lab.exe')
const dist = path.join(root, 'dist-app')

if (!fs.existsSync(exe)) {
  console.error('没找到 release 构建，先跑 npm run build')
  process.exit(1)
}

fs.rmSync(dist, { recursive: true, force: true })
fs.mkdirSync(dist, { recursive: true })
fs.copyFileSync(exe, path.join(dist, 'wb-expert-lab.exe'))
console.log('dist-app 已更新：' + path.relative(root, dist))
