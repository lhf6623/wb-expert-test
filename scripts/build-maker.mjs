// 打包独立授权生成器：分阶段打印 + 预检，避免「半路静默失败」看不出卡在哪。
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const exe = path.join(root, 'src-tauri', 'target', 'release', 'license-maker.exe')
const started = Date.now()

function log(message) {
  console.log('\n[build:maker] ' + message)
}

/** 走 shell 跑一行命令（Windows 下 npm 是 .cmd，必须经 shell） */
function runShell(commandLine) {
  log('$ ' + commandLine)
  const result = spawnSync(commandLine, { cwd: root, stdio: 'inherit', shell: true })
  if (result.error) throw new Error(commandLine + ' 启动失败：' + result.error.message)
  if (result.status !== 0) {
    console.error('\n[build:maker] 失败（退出码 ' + result.status + '）')
    process.exit(result.status ?? 1)
  }
}

/** 直接跑 exe（cargo / tasklist），避免 shell 拼接 */
function run(command, args) {
  log('$ ' + command + ' ' + args.join(' '))
  const result = spawnSync(command, args, { cwd: root, stdio: 'inherit' })
  if (result.error) throw new Error(command + ' 启动失败：' + result.error.message)
  if (result.status !== 0) {
    console.error('\n[build:maker] 失败（退出码 ' + result.status + '）')
    process.exit(result.status ?? 1)
  }
}

function isRunning(name) {
  if (process.platform !== 'win32') return false
  const result = spawnSync('tasklist', ['/FI', 'IMAGENAME eq ' + name, '/NH'], { encoding: 'utf8' })
  return (result.stdout || '').toLowerCase().includes(name.toLowerCase())
}

function assertWritable(file) {
  try {
    const handle = fs.openSync(file, 'r+')
    fs.closeSync(handle)
  } catch (error) {
    throw new Error('产物被占用：' + file + '（' + error.message + '）')
  }
}

try {
  if (isRunning('license-maker.exe')) {
    throw new Error('license-maker.exe 正在运行。先关掉生成器再打包 —— Windows 会锁住正在运行的 exe，链接阶段会失败。')
  }
  if (fs.existsSync(exe)) assertWritable(exe)

  log('第 1/2 步：构建前端（vue-tsc + vite，包含 maker 入口）')
  runShell('npm run build:web')

  log('第 2/2 步：编译 Rust 并链接 release（通常 1–2 分钟）')
  log('这段时间 cargo 没有任何输出是正常的，不是在卡死，不要关窗口。')
  run('cargo', [
    'build',
    '--manifest-path',
    'src-tauri/Cargo.toml',
    '--features',
    'issuer,custom-protocol',
    '--bin',
    'license-maker',
    '--release',
  ])

  if (!fs.existsSync(exe)) {
    throw new Error('编译返回成功，但没有找到产物：' + exe)
  }
  const stat = fs.statSync(exe)
  const seconds = Math.round((Date.now() - started) / 1000)
  log('完成（' + seconds + ' 秒）：' + exe + '（' + (stat.size / 1024 / 1024).toFixed(1) + ' MB）')
} catch (error) {
  console.error('\n[build:maker] ' + error.message)
  console.error('排查：1) 生成器是否还开着；2) 杀毒软件是否拦截；3) 内存是否不足；4) 终端/IDE 是否中途终止了进程。')
  process.exit(1)
}
