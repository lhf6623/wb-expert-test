// 把仓库根目录的前端/服务源码同步到桌面壳的 resources 里。
// 打包只认 src-tauri/resources，之前靠手工复制，很容易忘同步、发出去的是旧代码。
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const dest = path.join(root, 'src-tauri', 'resources', 'app');

const files = [
  'server.mjs',
  'config.json',
  'version.json',
  ['lib', 'automation.mjs'],
  ['lib', 'cdp.mjs'],
  ['lib', 'proc.mjs'],
  ['lib', 'wb.mjs'],
  ['public', 'index.html'],
  ['public', 'style.css'],
  ['public', 'app.js'],
];

fs.mkdirSync(path.join(dest, 'lib'), { recursive: true });
fs.mkdirSync(path.join(dest, 'public'), { recursive: true });

for (const entry of files) {
  const [from, to] = Array.isArray(entry) ? [path.join(root, entry[0], entry[1]), path.join(dest, entry[0], entry[1])] : [path.join(root, entry), path.join(dest, entry)];
  fs.copyFileSync(from, to);
  console.log('synced', path.relative(root, to));
}
console.log('\n完成：src-tauri/resources/app 已与源码一致');
