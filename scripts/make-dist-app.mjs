// 从 release 构建产物刷新免安装版 dist-app/（exe + resources 一起换，别只拷 exe）
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const rel = path.join(root, 'src-tauri', 'target', 'release');
const exe = path.join(rel, 'wb-expert-lab.exe');
const resSrc = path.join(rel, 'resources');
const dist = path.join(root, 'dist-app');

if (!fs.existsSync(exe) || !fs.existsSync(resSrc)) {
  console.error('没找到 release 产物，先跑 npx tauri build');
  process.exit(1);
}

fs.rmSync(path.join(dist, 'resources'), { recursive: true, force: true });
fs.mkdirSync(dist, { recursive: true });
fs.copyFileSync(exe, path.join(dist, 'wb-expert-lab.exe'));
fs.cpSync(resSrc, path.join(dist, 'resources'), { recursive: true });
// 运行期数据不该跟着发布包走
fs.rmSync(path.join(dist, 'resources', 'app', 'data'), { recursive: true, force: true });
console.log('dist-app 已更新：' + path.relative(root, dist));
