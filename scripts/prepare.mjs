// 打包前的一次性准备：补齐内置 node + 把源码同步进 resources。
// tauri 的 beforeBuildCommand / beforeDevCommand 都直接调它，保证"克隆下来就能打包"。
import { execFileSync } from 'node:child_process';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const step = (script) => {
  execFileSync(process.execPath, [path.join(root, 'scripts', script)], { stdio: 'inherit', cwd: root });
};

step('fetch-node.mjs');
step('sync-resources.mjs');
