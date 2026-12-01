// 把内置 node 运行时准备到 src-tauri/resources/wbnode.exe。
// 它是个"被改名的 node.exe"（依赖，不是源码），105MB 放不进 GitHub，
// 所以不入库，改为构建时按需获取：
//   1. 环境变量 WB_NODE_EXE 指定的 node.exe
//   2. 系统已安装的 node（where node）
//   3. 都没有就从 npmmirror 下载固定版本，解包取出 node.exe 并校验版本
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dest = path.join(root, 'src-tauri', 'resources', 'wbnode.exe');
const PINNED = '26.12.1';
const MIN_BYTES = 30 * 1024 * 1024; // 明显的坏文件/占位文件直接重取

const log = (m) => console.log('[fetch-node] ' + m);

function nodeVersion(exe) {
  try {
    return execFileSync(exe, ['--version'], { encoding: 'utf8', windowsHide: true, timeout: 20000 }).trim();
  } catch { return ''; }
}

function useExisting() {
  if (!fs.existsSync(dest)) return false;
  const size = fs.statSync(dest).size;
  const ver = nodeVersion(dest);
  if (size < MIN_BYTES || !ver) {
    log('现有 wbnode.exe 不可用（' + size + ' 字节, ' + (ver || '跑不起来') + '），重新获取');
    return false;
  }
  log('已就绪：' + path.relative(root, dest) + '（' + ver + '，' + Math.round(size / 1024 / 1024) + 'MB）');
  return true;
}

function findSystemNode() {
  if (process.env.WB_NODE_EXE && fs.existsSync(process.env.WB_NODE_EXE)) return process.env.WB_NODE_EXE;
  const which = process.platform === 'win32' ? 'where' : 'which';
  try {
    const out = execFileSync(which, ['node'], { encoding: 'utf8', windowsHide: true, timeout: 10000 });
    for (const line of out.split(/\r?\n/)) {
      const p = line.trim();
      if (p && /\.exe$/i.test(p) && fs.existsSync(p)) return p;
    }
  } catch {}
  // 兜底：Node 自己所在位置
  if (process.platform === 'win32' && process.execPath.endsWith('node.exe')) return process.execPath;
  return '';
}

async function download() {
  const zipName = 'node-v' + PINNED + '-win-x64.zip';
  const url = 'https://npmmirror.com/mirrors/node/v' + PINNED + '/' + zipName;
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wbnode-'));
  const zip = path.join(tmp, zipName);
  log('本机没有可用的 node，下载固定版本 v' + PINNED + '：' + url);
  const res = await fetch(url, { signal: AbortSignal.timeout(300000) });
  if (!res.ok) throw new Error('下载失败：HTTP ' + res.status);
  fs.writeFileSync(zip, Buffer.from(await res.arrayBuffer()));
  const outDir = path.join(tmp, 'x');
  execFileSync('powershell', ['-NoProfile', '-Command', 'Expand-Archive -LiteralPath ' + JSON.stringify(zip) + ' -DestinationPath ' + JSON.stringify(outDir) + ' -Force'], { windowsHide: true, timeout: 120000 });
  const exe = path.join(outDir, 'node-v' + PINNED + '-win-x64', 'node.exe');
  if (!fs.existsSync(exe)) throw new Error('解包后没找到 node.exe');
  return exe;
}

fs.mkdirSync(path.dirname(dest), { recursive: true });
if (!useExisting()) {
  const src = findSystemNode();
  let staged = '';
  if (src) {
    log('使用本机 node：' + src);
    staged = src;
  } else {
    staged = await download();
  }
  const ver = nodeVersion(staged);
  if (!ver) throw new Error('取到的 node 跑不起来：' + staged);
  fs.copyFileSync(staged, dest);
  const size = fs.statSync(dest).size;
  log('已放置：' + path.relative(root, dest) + '（' + ver + '，' + Math.round(size / 1024 / 1024) + 'MB）');
}
